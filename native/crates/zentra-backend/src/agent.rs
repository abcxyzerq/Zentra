//! MCP request handling for the agent bridge: the HTTP checks and the JSON-RPC envelope.
//! `Forward` carries `tools/list` and `tools/call` to the host application.

use crate::token;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Request, Response, body::Bytes, service::service_fn};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex as StdMutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{oneshot, watch},
    task::JoinHandle,
};

const SUPPORTED_PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_BODY: usize = 4 * 1024 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const BACKTEST_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_TIMEOUT: Duration = Duration::from_secs(600);
const INSTRUCTIONS: &str = include_str!("agent_instructions.md");

pub struct HttpIn<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub authorization: Option<&'a str>,
    /// The `Mcp-Session-Id` header: tells one connected agent from another.
    pub session: Option<&'a str>,
    pub body: &'a [u8],
}

#[derive(Debug, PartialEq)]
pub enum HttpOut {
    Json(u16, Value),
    /// The `initialize` reply, with the session id the client sends back on every later request.
    Initialized(Value, String),
    Empty(u16),
}

/// Sends a request to the host application and waits for its reply.
pub trait Forward: Send + Sync {
    fn call(
        &self,
        method: &str,
        params: Value,
        session: Option<&str>,
        timeout: Duration,
    ) -> impl Future<Output = Result<Value, String>> + Send;
}

/// How long the host gets to answer a forwarded call.
pub fn call_timeout(method: &str, params: &Value) -> Duration {
    if method != "tools/call" {
        return DEFAULT_TIMEOUT;
    }
    match params["name"].as_str() {
        Some("backtest" | "backtest_sweep") => BACKTEST_TIMEOUT,
        Some("perf_sample") => {
            let ms = params["arguments"]["durationMs"].as_u64().unwrap_or(0);
            (DEFAULT_TIMEOUT + Duration::from_millis(ms)).min(MAX_TIMEOUT)
        }
        _ => DEFAULT_TIMEOUT,
    }
}

fn rpc_error(status: u16, id: Value, code: i32, message: &str) -> HttpOut {
    HttpOut::Json(
        status,
        json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    )
}

pub async fn handle(req: HttpIn<'_>, port: u16, token: &str, fwd: &impl Forward) -> HttpOut {
    if req.origin.is_some() {
        return HttpOut::Empty(403);
    }
    let host_ok = req
        .host
        .is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    if !host_ok {
        return HttpOut::Empty(403);
    }
    let bearer = req.authorization.and_then(|a| a.strip_prefix("Bearer "));
    if token.is_empty() || !bearer.is_some_and(|b| token::same(b, token)) {
        return HttpOut::Empty(401);
    }
    if req.path != "/mcp" {
        return HttpOut::Empty(404);
    }
    if req.method != "POST" {
        return HttpOut::Empty(405);
    }
    if req.body.len() > MAX_BODY {
        return HttpOut::Empty(413);
    }

    let msg: Value = match serde_json::from_slice(req.body) {
        Ok(v) => v,
        Err(_) => return rpc_error(400, Value::Null, -32700, "parse error"),
    };
    if !msg.is_object() {
        return rpc_error(400, Value::Null, -32600, "batches are not supported");
    }
    let Some(id) = msg.get("id").cloned() else {
        return HttpOut::Empty(202);
    };
    if msg.get("method").is_none() && (msg.get("result").is_some() || msg.get("error").is_some()) {
        return HttpOut::Empty(202);
    }
    let Some(method) = msg["method"].as_str() else {
        return rpc_error(400, id, -32600, "invalid request");
    };
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = SUPPORTED_PROTOCOLS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&SUPPORTED_PROTOCOLS[0]);
            HttpOut::Initialized(
                json!({"jsonrpc": "2.0", "id": id, "result": {
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "zentra", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }}),
                token::random_hex(16),
            )
        }
        "ping" => HttpOut::Json(200, json!({"jsonrpc": "2.0", "id": id, "result": {}})),
        "tools/list" | "tools/call" => {
            let timeout = call_timeout(method, &params);
            match fwd.call(method, params, req.session, timeout).await {
                Ok(result) => {
                    HttpOut::Json(200, json!({"jsonrpc": "2.0", "id": id, "result": result}))
                }
                Err(message) => rpc_error(200, id, -32603, &message),
            }
        }
        _ => rpc_error(200, id, -32601, "method not found"),
    }
}

pub type Emit = Box<dyn Fn(u64, &str, Value, Option<&str>) -> Result<(), String> + Send + Sync>;
type Reply = Result<Value, String>;

/// Calls waiting for the host application's answer. `emit` hands a request to the host.
pub struct Pending {
    next: AtomicU64,
    map: StdMutex<HashMap<u64, oneshot::Sender<Reply>>>,
    emit: Emit,
}

/// Removes the entry however the call ends, including a dropped future.
struct Slot<'a>(&'a Pending, u64);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.map.lock().unwrap().remove(&self.1);
    }
}

impl Pending {
    pub fn new(emit: Emit) -> Self {
        Self { next: AtomicU64::new(1), map: StdMutex::default(), emit }
    }

    pub fn reply(&self, id: u64, out: Reply) {
        if let Some(tx) = self.map.lock().unwrap().remove(&id) {
            let _ = tx.send(out);
        }
    }

    pub fn fail_all(&self, message: &str) {
        for (_, tx) in self.map.lock().unwrap().drain() {
            let _ = tx.send(Err(message.to_string()));
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.map.lock().unwrap().len()
    }
}

impl Forward for Pending {
    async fn call(
        &self,
        method: &str,
        params: Value,
        session: Option<&str>,
        timeout: Duration,
    ) -> Reply {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.map.lock().unwrap().insert(id, tx);
        let _slot = Slot(self, id);
        (self.emit)(id, method, params, session)?;
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(out)) => out,
            Ok(Err(_)) => Err("agent bridge turned off".into()),
            Err(_) => Err("Zentra did not answer in time".into()),
        }
    }
}

pub type TokenFn = Arc<dyn Fn() -> String + Send + Sync>;

pub struct Running {
    pub port: u16,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Running {
    /// Closes the listener and every open connection, then waits until the port is free.
    pub async fn stop(self) {
        let _ = self.stop.send(true);
        let _ = self.task.await;
    }
}

fn reply_of(out: HttpOut) -> Response<Full<Bytes>> {
    let (status, body, session) = match out {
        HttpOut::Json(s, v) => (s, v.to_string(), None),
        HttpOut::Initialized(v, id) => (200, v.to_string(), Some(id)),
        HttpOut::Empty(s) => (s, String::new(), None),
    };
    let mut res = Response::new(Full::new(Bytes::from(body)));
    if let Some(id) = session.and_then(|id| id.parse().ok()) {
        res.headers_mut().insert("mcp-session-id", id);
    }
    *res.status_mut() =
        hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    if status == 200 {
        res.headers_mut().insert("content-type", "application/json".parse().unwrap());
    }
    res
}

async fn serve(
    req: Request<hyper::body::Incoming>,
    port: u16,
    token: TokenFn,
    pending: Arc<Pending>,
) -> Response<Full<Bytes>> {
    let (parts, body) = req.into_parts();
    let header = |name: &str| {
        parts.headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
    };
    let (host, origin, auth, session) = (
        header("host"),
        header("origin"),
        header("authorization"),
        header("mcp-session-id"),
    );
    let body = match Limited::new(body, MAX_BODY + 1).collect().await {
        Ok(b) => b.to_bytes(),
        Err(e) if e.downcast_ref::<http_body_util::LengthLimitError>().is_some() => {
            return reply_of(HttpOut::Empty(413));
        }
        Err(_) => return reply_of(HttpOut::Empty(400)),
    };
    let req = HttpIn {
        method: parts.method.as_str(),
        path: parts.uri.path(),
        host: host.as_deref(),
        origin: origin.as_deref(),
        authorization: auth.as_deref(),
        session: session.as_deref(),
        body: &body,
    };
    reply_of(handle(req, port, &token(), &*pending).await)
}

/// Binds 127.0.0.1:`port` (0 picks a free one) and serves MCP until `Running::stop`.
pub async fn start(port: u16, token: TokenFn, pending: Arc<Pending>) -> std::io::Result<Running> {
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    let (stop, mut stopped) = watch::channel(false);
    let task = tokio::spawn(async move {
        loop {
            let stream = tokio::select! {
                _ = stopped.changed() => break,
                accepted = listener.accept() => match accepted {
                    Ok((s, _)) => s,
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        continue;
                    }
                },
            };
            let (token, pending, mut stopped) = (token.clone(), pending.clone(), stopped.clone());
            tokio::spawn(async move {
                let svc = service_fn(move |r| {
                    let (t, p) = (token.clone(), pending.clone());
                    async move { Ok::<_, std::convert::Infallible>(serve(r, port, t, p).await) }
                });
                let conn = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), svc);
                tokio::pin!(conn);
                tokio::select! {
                    _ = conn.as_mut() => {}
                    _ = stopped.changed() => {
                        conn.as_mut().graceful_shutdown();
                        let _ = tokio::time::timeout(Duration::from_secs(2), conn).await;
                    }
                }
            });
        }
    });
    Ok(Running { port, stop, task })
}

/// Standalone MCP agent server controller decoupled from any UI framework.
pub struct AgentServer {
    app_data_dir: PathBuf,
    pub pending: Arc<Pending>,
    running: tokio::sync::Mutex<Option<Running>>,
}

impl AgentServer {
    pub fn new(app_data_dir: impl Into<PathBuf>, emit: Emit) -> Self {
        Self {
            app_data_dir: app_data_dir.into(),
            pending: Arc::new(Pending::new(emit)),
            running: Default::default(),
        }
    }

    fn token_path(&self) -> Result<PathBuf, String> {
        fs::create_dir_all(&self.app_data_dir).map_err(|e| e.to_string())?;
        Ok(self.app_data_dir.join("agent-token"))
    }

    /// Starts or stops the listener and returns the port. Stopping fails every call still waiting.
    pub async fn enable(&self, on: bool) -> Result<u16, String> {
        let mut running = self.running.lock().await;
        if on {
            if let Some(r) = running.as_ref() {
                return Ok(r.port);
            }
            let path = self.token_path()?;
            ensure_token(&path)?;
            let token: TokenFn = Arc::new(move || read_token(&path));
            let r = start(configured_port(), token, self.pending.clone())
                .await
                .map_err(|e| e.to_string())?;
            let port = r.port;
            *running = Some(r);
            Ok(port)
        } else {
            disable(running.take(), &self.pending).await;
            Ok(configured_port())
        }
    }

    pub fn token(&self) -> Result<String, String> {
        ensure_token(&self.token_path()?)
    }

    pub fn reset_token(&self) -> Result<String, String> {
        let fresh = token::random_hex(32);
        write_token(&self.token_path()?, &fresh)?;
        Ok(fresh)
    }

    pub fn reply(&self, id: u64, result: Option<Value>, error: Option<String>) {
        self.pending.reply(
            id,
            match error {
                Some(e) => Err(e),
                None => Ok(result.unwrap_or(Value::Null)),
            },
        );
    }

    pub fn cpu_sample() -> Option<f64> {
        crate::power::cpu_ms()
    }
}

fn configured_port() -> u16 {
    std::env::var("ZENTRA_AGENT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18769)
}

/// Written beside the target and renamed over it; 0600 on Unix.
fn write_token(path: &Path, value: &str) -> Result<(), String> {
    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
    let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("agent-token");
    let tmp = path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()));
    let write_res: std::io::Result<()> = (|| {
        #[cfg(unix)]
        {
            use std::{io::Write, os::unix::fs::OpenOptionsExt};
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(value.as_bytes())?;
        }
        #[cfg(not(unix))]
        fs::write(&tmp, value)?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Err(e) = fs::rename(&tmp, path) {
        #[cfg(windows)]
        {
            if path.exists() {
                let _ = fs::remove_file(path);
                if fs::rename(&tmp, path).is_ok() {
                    return Ok(());
                }
            }
        }
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

fn read_token(path: &Path) -> String {
    fs::read_to_string(path).map(|t| t.trim().to_string()).unwrap_or_default()
}

fn ensure_token(path: &Path) -> Result<String, String> {
    let current = read_token(path);
    if !current.is_empty() {
        return Ok(current);
    }
    let fresh = token::random_hex(32);
    write_token(path, &fresh)?;
    Ok(fresh)
}

/// Fails the waiting calls first so their clients get the error, then closes the listener.
async fn disable(running: Option<Running>, pending: &Pending) {
    pending.fail_all("agent bridge turned off");
    if let Some(r) = running {
        r.stop().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<(String, Value)>>,
        sessions: Mutex<Vec<Option<String>>>,
        reply: Mutex<Option<Result<Value, String>>>,
    }

    impl Forward for Fake {
        async fn call(
            &self,
            method: &str,
            params: Value,
            session: Option<&str>,
            _t: Duration,
        ) -> Result<Value, String> {
            self.calls.lock().unwrap().push((method.into(), params));
            self.sessions.lock().unwrap().push(session.map(str::to_owned));
            self.reply.lock().unwrap().take().unwrap_or(Ok(json!({})))
        }
    }

    const TOKEN: &str = "tok";

    async fn post(body: &str, fwd: &Fake) -> HttpOut {
        send("POST", "/mcp", Some("127.0.0.1:18769"), None, Some("Bearer tok"), body.as_bytes(), fwd)
            .await
    }

    async fn send(
        method: &str,
        path: &str,
        host: Option<&str>,
        origin: Option<&str>,
        auth: Option<&str>,
        body: &[u8],
        fwd: &Fake,
    ) -> HttpOut {
        let req = HttpIn {
            method,
            path,
            host,
            origin,
            authorization: auth,
            session: None,
            body,
        };
        handle(req, 18769, TOKEN, fwd).await
    }

    fn json_of(out: HttpOut) -> Value {
        match out {
            HttpOut::Json(_, v) | HttpOut::Initialized(v, _) => v,
            other => panic!("expected json, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn refuses_origin() {
        let f = Fake::default();
        let out = send(
            "POST",
            "/mcp",
            Some("127.0.0.1:18769"),
            Some("https://evil.com"),
            Some("Bearer tok"),
            b"{}",
            &f,
        )
        .await;
        assert_eq!(out, HttpOut::Empty(403));
    }

    #[tokio::test]
    async fn refuses_foreign_host() {
        let f = Fake::default();
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        for (host, want) in
            [("evil.com:18769", 403), ("localhost:18769", 200), ("127.0.0.1:18769", 200)]
        {
            let out = send("POST", "/mcp", Some(host), None, Some("Bearer tok"), body, &f).await;
            let status = match out {
                HttpOut::Json(s, _) | HttpOut::Empty(s) => s,
                HttpOut::Initialized(..) => 200,
            };
            assert_eq!(status, want, "{host}");
        }
        let out = send("POST", "/mcp", None, None, Some("Bearer tok"), body, &f).await;
        assert_eq!(out, HttpOut::Empty(403));
    }

    #[tokio::test]
    async fn refuses_bad_token() {
        let f = Fake::default();
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        for auth in [None, Some("Bearer nope"), Some("tok"), Some("Bearer ")] {
            let out = send("POST", "/mcp", Some("127.0.0.1:18769"), None, auth, body, &f).await;
            assert_eq!(out, HttpOut::Empty(401));
        }
        assert!(f.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn get_is_405() {
        let out = send(
            "GET",
            "/mcp",
            Some("127.0.0.1:18769"),
            None,
            Some("Bearer tok"),
            b"",
            &Fake::default(),
        )
        .await;
        assert_eq!(out, HttpOut::Empty(405));
    }

    #[tokio::test]
    async fn other_path_is_404() {
        let out = send(
            "POST",
            "/x",
            Some("127.0.0.1:18769"),
            None,
            Some("Bearer tok"),
            b"{}",
            &Fake::default(),
        )
        .await;
        assert_eq!(out, HttpOut::Empty(404));
    }

    #[tokio::test]
    async fn oversize_body_is_413() {
        let big = vec![b' '; MAX_BODY + 1];
        let out = send(
            "POST",
            "/mcp",
            Some("127.0.0.1:18769"),
            None,
            Some("Bearer tok"),
            &big,
            &Fake::default(),
        )
        .await;
        assert_eq!(out, HttpOut::Empty(413));
    }

    #[tokio::test]
    async fn initialize_echoes_supported_version() {
        let f = Fake::default();
        for (ask, want) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25")] {
            let body =
                json!({"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":ask}});
            let v = json_of(post(&body.to_string(), &f).await);
            assert_eq!(v["id"], 7);
            assert_eq!(v["result"]["protocolVersion"], want);
            assert!(v["result"]["capabilities"]["tools"].is_object());
            assert_eq!(v["result"]["serverInfo"]["name"], "zentra");
            assert!(!v["result"]["instructions"].as_str().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn notification_is_202() {
        let out =
            post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &Fake::default())
                .await;
        assert_eq!(out, HttpOut::Empty(202));
    }

    #[tokio::test]
    async fn ping_is_empty_result() {
        let v =
            json_of(post(r#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#, &Fake::default()).await);
        assert_eq!(v, json!({"jsonrpc":"2.0","id":"a","result":{}}));
    }

    #[tokio::test]
    async fn protocol_errors() {
        let f = Fake::default();
        let v = json_of(post(r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#, &f).await);
        assert_eq!(v["error"]["code"], -32601);
        let v = json_of(post(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#, &f).await);
        assert_eq!(v["error"]["code"], -32600);
        let v = json_of(post("{not json", &f).await);
        assert_eq!(v["error"]["code"], -32700);
        assert_eq!(v["id"], Value::Null);
    }

    #[tokio::test]
    async fn tools_call_forwards() {
        let f = Fake::default();
        *f.reply.lock().unwrap() = Some(Ok(json!({"content": []})));
        let params = json!({"name": "get_state", "arguments": {}});
        let body = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":params});
        let v = json_of(post(&body.to_string(), &f).await);
        assert_eq!(v, json!({"jsonrpc":"2.0","id":3,"result":{"content":[]}}));
        assert_eq!(f.calls.lock().unwrap()[0], ("tools/call".to_string(), params));

        *f.reply.lock().unwrap() = Some(Err("host gone".into()));
        let v = json_of(post(&body.to_string(), &f).await);
        assert_eq!(v["error"]["code"], -32603);
        assert_eq!(v["error"]["message"], "host gone");
    }

    #[tokio::test]
    async fn initialize_issues_a_fresh_session_each_time() {
        let f = Fake::default();
        let body = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}).to_string();
        let id_of = |out: HttpOut| match out {
            HttpOut::Initialized(_, id) => id,
            other => panic!("expected a session, got {other:?}"),
        };
        let (a, b) = (id_of(post(&body, &f).await), id_of(post(&body, &f).await));
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[tokio::test]
    async fn tools_call_forwards_the_session() {
        let f = Fake::default();
        let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_state"}})
            .to_string();
        let req = HttpIn {
            method: "POST",
            path: "/mcp",
            host: Some("127.0.0.1:18769"),
            origin: None,
            authorization: Some("Bearer tok"),
            session: Some("s1"),
            body: body.as_bytes(),
        };
        handle(req, 18769, TOKEN, &f).await;
        post(&body, &f).await;
        assert_eq!(*f.sessions.lock().unwrap(), vec![Some("s1".to_string()), None]);
    }

    #[test]
    fn call_timeouts() {
        let call = |name: &str, args: Value| json!({"name": name, "arguments": args});
        let t = |p: Value| call_timeout("tools/call", &p);
        assert_eq!(t(call("get_state", json!({}))), Duration::from_secs(30));
        assert_eq!(call_timeout("tools/list", &Value::Null), Duration::from_secs(30));
        assert_eq!(t(call("perf_sample", json!({"durationMs": 5000}))), Duration::from_secs(35));
        assert_eq!(t(call("backtest", json!({}))), Duration::from_secs(600));
        assert_eq!(t(call("backtest_sweep", json!({}))), Duration::from_secs(600));
        assert_eq!(
            t(call("perf_sample", json!({"durationMs": 10_000_000}))),
            Duration::from_secs(600)
        );
    }

    fn pending_with_log() -> (Arc<Pending>, Arc<Mutex<Vec<u64>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let p = Pending::new(Box::new(move |id, _m, _p, _s| {
            l.lock().unwrap().push(id);
            Ok(())
        }));
        (Arc::new(p), log)
    }

    async fn first_id(log: &Arc<Mutex<Vec<u64>>>) -> u64 {
        loop {
            if let Some(id) = log.lock().unwrap().first().copied() {
                return id;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn reply_resolves_call() {
        let (p, log) = pending_with_log();
        let p2 = p.clone();
        let call = tokio::spawn(async move {
            p2.call("tools/list", json!({}), None, Duration::from_secs(5)).await
        });
        let id = first_id(&log).await;
        p.reply(id, Ok(json!({"ok": 1})));
        assert_eq!(call.await.unwrap(), Ok(json!({"ok": 1})));
        assert_eq!(p.len(), 0);
    }

    #[tokio::test]
    async fn timeout_drops_entry() {
        let (p, _log) = pending_with_log();
        let out = p.call("tools/list", json!({}), None, Duration::from_millis(50)).await;
        assert_eq!(out, Err("Zentra did not answer in time".to_string()));
        assert_eq!(p.len(), 0);
    }

    #[tokio::test]
    async fn disable_fails_pending() {
        let (p, log) = pending_with_log();
        let p2 = p.clone();
        let call = tokio::spawn(async move {
            p2.call("tools/list", json!({}), None, Duration::from_secs(5)).await
        });
        first_id(&log).await;
        p.fail_all("agent bridge turned off");
        assert_eq!(call.await.unwrap(), Err("agent bridge turned off".to_string()));
        assert_eq!(p.len(), 0);
    }

    #[tokio::test]
    async fn dropped_call_drops_entry() {
        let (p, log) = pending_with_log();
        let p2 = p.clone();
        let call = tokio::spawn(async move {
            p2.call("tools/list", json!({}), None, Duration::from_secs(5)).await
        });
        first_id(&log).await;
        call.abort();
        let _ = call.await;
        assert_eq!(p.len(), 0);
    }

    #[tokio::test]
    async fn failed_emit_is_an_error() {
        let p = Pending::new(Box::new(|_, _, _, _| Err("no window".into())));
        let out = p.call("tools/list", json!({}), None, Duration::from_secs(5)).await;
        assert_eq!(out, Err("no window".to_string()));
        assert_eq!(p.len(), 0);
    }

    async fn raw(port: u16, body: &str) -> std::io::Result<String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer tok\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).await?;
        let mut out = String::new();
        s.read_to_string(&mut out).await?;
        Ok(out)
    }

    #[tokio::test]
    async fn server_binds_and_closes() {
        let (p, _log) = pending_with_log();
        let running = start(0, Arc::new(|| "tok".to_string()), p).await.unwrap();
        let port = running.port;
        let out = raw(port, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.contains(r#""result":{}"#), "{out}");
        running.stop().await;
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }

    #[tokio::test]
    async fn server_rejects_oversize_body() {
        let (p, _log) = pending_with_log();
        let running = start(0, Arc::new(|| "tok".to_string()), p).await.unwrap();
        let out = raw(running.port, &" ".repeat(MAX_BODY + 10)).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 413"), "{out}");
        running.stop().await;
    }

    #[tokio::test]
    async fn disable_answers_in_flight_call() {
        let (p, log) = pending_with_log();
        let running = start(0, Arc::new(|| "tok".to_string()), p.clone()).await.unwrap();
        let port = running.port;
        let body =
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_state"}}"#;
        let client = tokio::spawn(async move { raw(port, body).await });
        first_id(&log).await;
        disable(Some(running), &p).await;
        let out = client.await.unwrap().unwrap();
        assert!(out.contains("agent bridge turned off"), "{out}");
        assert_eq!(p.len(), 0);
    }

    #[tokio::test]
    async fn empty_token_refuses_everything() {
        let f = Fake::default();
        let req = HttpIn {
            method: "POST",
            path: "/mcp",
            host: Some("127.0.0.1:1"),
            origin: None,
            authorization: Some("Bearer "),
            session: None,
            body: b"{}",
        };
        assert_eq!(handle(req, 1, "", &f).await, HttpOut::Empty(401));
    }

    #[tokio::test]
    async fn client_response_is_202() {
        let f = Fake::default();
        let out = post(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#, &f).await;
        assert_eq!(out, HttpOut::Empty(202));
        let out = post(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-1,"message":"x"}}"#, &f).await;
        assert_eq!(out, HttpOut::Empty(202));
    }

    #[cfg(windows)]
    #[test]
    fn cpu_sample_reads_this_process() {
        let t = std::time::Instant::now();
        while t.elapsed() < std::time::Duration::from_millis(50) {
            std::hint::black_box(0u64.wrapping_add(1));
        }
        assert!(crate::power::cpu_ms().is_some_and(|ms| ms >= 0.0));
    }
}
