//! MCP request handling for the agent bridge: the HTTP checks and the JSON-RPC envelope.
//! No socket and no Tauri here; `Forward` carries `tools/list` and `tools/call` to the webview.

use crate::token;
use serde_json::{json, Value};
use std::{future::Future, time::Duration};

const SUPPORTED_PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_BODY: usize = 4 * 1024 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const BACKTEST_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_TIMEOUT: Duration = Duration::from_secs(600);
const INSTRUCTIONS: &str = include_str!("agent_instructions.md");

#[cfg_attr(not(test), allow(dead_code))]
pub struct HttpIn<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub authorization: Option<&'a str>,
    pub body: &'a [u8],
}

#[derive(Debug, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum HttpOut {
    Json(u16, Value),
    Empty(u16),
}

/// Sends a request to the webview and waits for its reply.
#[cfg_attr(not(test), allow(dead_code))]
pub trait Forward: Send + Sync {
    fn call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> impl Future<Output = Result<Value, String>> + Send;
}

/// How long the webview gets to answer a forwarded call.
#[cfg_attr(not(test), allow(dead_code))]
pub fn call_timeout(method: &str, params: &Value) -> Duration {
    if method != "tools/call" {
        return DEFAULT_TIMEOUT;
    }
    match params["name"].as_str() {
        Some("backtest") => BACKTEST_TIMEOUT,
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

#[cfg_attr(not(test), allow(dead_code))]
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
    if !bearer.is_some_and(|b| token::same(b, token)) {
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
            HttpOut::Json(
                200,
                json!({"jsonrpc": "2.0", "id": id, "result": {
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "zentra", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }}),
            )
        }
        "ping" => HttpOut::Json(200, json!({"jsonrpc": "2.0", "id": id, "result": {}})),
        "tools/list" | "tools/call" => {
            let timeout = call_timeout(method, &params);
            match fwd.call(method, params, timeout).await {
                Ok(result) => {
                    HttpOut::Json(200, json!({"jsonrpc": "2.0", "id": id, "result": result}))
                }
                Err(message) => rpc_error(200, id, -32603, &message),
            }
        }
        _ => rpc_error(200, id, -32601, "method not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<(String, Value)>>,
        reply: Mutex<Option<Result<Value, String>>>,
    }

    impl Forward for Fake {
        async fn call(&self, method: &str, params: Value, _t: Duration) -> Result<Value, String> {
            self.calls.lock().unwrap().push((method.into(), params));
            self.reply.lock().unwrap().take().unwrap_or(Ok(json!({})))
        }
    }

    const TOKEN: &str = "tok";

    async fn post(body: &str, fwd: &Fake) -> HttpOut {
        send("POST", "/mcp", Some("127.0.0.1:18769"), None, Some("Bearer tok"), body.as_bytes(), fwd).await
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
        let req = HttpIn { method, path, host, origin, authorization: auth, body };
        handle(req, 18769, TOKEN, fwd).await
    }

    fn json_of(out: HttpOut) -> Value {
        match out {
            HttpOut::Json(_, v) => v,
            other => panic!("expected json, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn refuses_origin() {
        let f = Fake::default();
        let out = send("POST", "/mcp", Some("127.0.0.1:18769"), Some("https://evil.com"), Some("Bearer tok"), b"{}", &f).await;
        assert_eq!(out, HttpOut::Empty(403));
    }

    #[tokio::test]
    async fn refuses_foreign_host() {
        let f = Fake::default();
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        for (host, want) in [("evil.com:18769", 403), ("localhost:18769", 200), ("127.0.0.1:18769", 200)] {
            let out = send("POST", "/mcp", Some(host), None, Some("Bearer tok"), body, &f).await;
            let status = match out { HttpOut::Json(s, _) | HttpOut::Empty(s) => s };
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
        let out = send("GET", "/mcp", Some("127.0.0.1:18769"), None, Some("Bearer tok"), b"", &Fake::default()).await;
        assert_eq!(out, HttpOut::Empty(405));
    }

    #[tokio::test]
    async fn other_path_is_404() {
        let out = send("POST", "/x", Some("127.0.0.1:18769"), None, Some("Bearer tok"), b"{}", &Fake::default()).await;
        assert_eq!(out, HttpOut::Empty(404));
    }

    #[tokio::test]
    async fn oversize_body_is_413() {
        let big = vec![b' '; MAX_BODY + 1];
        let out = send("POST", "/mcp", Some("127.0.0.1:18769"), None, Some("Bearer tok"), &big, &Fake::default()).await;
        assert_eq!(out, HttpOut::Empty(413));
    }

    #[tokio::test]
    async fn initialize_echoes_supported_version() {
        let f = Fake::default();
        for (ask, want) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25")] {
            let body = json!({"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":ask}});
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
        let out = post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &Fake::default()).await;
        assert_eq!(out, HttpOut::Empty(202));
    }

    #[tokio::test]
    async fn ping_is_empty_result() {
        let v = json_of(post(r#"{"jsonrpc":"2.0","id":"a","method":"ping"}"#, &Fake::default()).await);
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

        *f.reply.lock().unwrap() = Some(Err("webview gone".into()));
        let v = json_of(post(&body.to_string(), &f).await);
        assert_eq!(v["error"]["code"], -32603);
        assert_eq!(v["error"]["message"], "webview gone");
    }

    #[test]
    fn call_timeouts() {
        let call = |name: &str, args: Value| json!({"name": name, "arguments": args});
        let t = |p: Value| call_timeout("tools/call", &p);
        assert_eq!(t(call("get_state", json!({}))), Duration::from_secs(30));
        assert_eq!(call_timeout("tools/list", &Value::Null), Duration::from_secs(30));
        assert_eq!(t(call("perf_sample", json!({"durationMs": 5000}))), Duration::from_secs(35));
        assert_eq!(t(call("backtest", json!({}))), Duration::from_secs(600));
        assert_eq!(t(call("perf_sample", json!({"durationMs": 10_000_000}))), Duration::from_secs(600));
    }
}
