//! Zentra Journal runs inside Zentra: a Next.js server with SQLite, shipped as a resource
//! with the Node runtime that runs it, started the first time the Journal panel opens and
//! stopped with the app. It listens on loopback only; its data lives in `<app data>/journal`.

use std::fs::{self, File};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Manager;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// The port the journal prefers. A fixed port keeps its origin, and with it the journal's
/// own saved settings (theme, privacy, profile), the same from one launch to the next.
const PREFERRED_PORT: u16 = 18767;
/// A slow disk can take a while to load the server's modules on a cold start.
const START_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct JournalServer(Mutex<Option<(Child, u16)>>);

impl JournalServer {
    /// Stops the server; the app calls it on exit so the port and the database are released.
    pub fn stop(&self) {
        if let Some((mut child, _)) = self.0.lock().unwrap().take() {
            let _ = child.kill();
        }
    }
}

fn free_port() -> Result<u16, String> {
    if TcpListener::bind(("127.0.0.1", PREFERRED_PORT)).is_ok() {
        return Ok(PREFERRED_PORT);
    }
    Ok(TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port())
}

fn start(app: &tauri::AppHandle) -> Result<(Child, u16), String> {
    let root: PathBuf = app.path().resource_dir().map_err(|e| e.to_string())?.join("journal");
    let node = root.join("node").join("node.exe");
    let web = root.join("server").join("apps").join("web");
    if !node.exists() || !web.join("server.js").exists() {
        return Err("This build of Zentra does not include the journal. Run `npm run desktop:journal`, then build again.".into());
    }
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?.join("journal");
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let log = File::create(data.join("server.log")).map_err(|e| e.to_string())?;
    let port = free_port()?;
    let mut command = Command::new(node);
    command
        .arg(web.join("server.js"))
        .current_dir(&web)
        .env("NODE_ENV", "production")
        .env("PORT", port.to_string())
        // Loopback only: the journal has no password by default.
        .env("HOSTNAME", "127.0.0.1")
        .env("JOURNAL_DATA_DIR", &data)
        .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(log));
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console behind the app.
    let child = command.spawn().map_err(|e| format!("The journal could not start: {e}"))?;
    Ok((child, port))
}

/// Waits until the server accepts connections, or gives up when it exits or takes too long.
fn wait_ready(server: &JournalServer, port: u16) -> Result<(), String> {
    let started = Instant::now();
    while started.elapsed() < START_TIMEOUT {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Ok(());
        }
        if let Some((child, _)) = server.0.lock().unwrap().as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("The journal stopped while starting ({status}). Its log is journal/server.log in Zentra's data folder."));
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("The journal did not start within a minute.".into())
}

/// The journal's address, starting its server first if it is not running.
#[tauri::command]
pub async fn journal_url(app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let server = app.state::<JournalServer>();
        let port = {
            let mut slot = server.0.lock().unwrap();
            // A server that exited (crashed, or killed from outside) is started again.
            let alive = matches!(slot.as_mut().map(|(child, _)| child.try_wait()), Some(Ok(None)));
            if !alive {
                *slot = Some(start(&app)?);
            }
            slot.as_ref().map(|(_, port)| *port).unwrap()
        };
        wait_ready(&server, port)?;
        Ok(format!("http://127.0.0.1:{port}/"))
    })
    .await
    .map_err(|e| e.to_string())?
}
