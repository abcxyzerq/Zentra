//! One Zentra at a time: the first listens on a local port, a second asks it to come to the front
//! and ends.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use iced::Subscription;
use iced::futures::SinkExt;

/// Not one of the MetaTrader 5 relay ports.
pub const PORT: u16 = 18760;
const ASK: &str = "zentra-show\n";
const ANSWER: &str = "zentra-ok\n";

static LISTENER: OnceLock<TcpListener> = OnceLock::new();

/// `None` when another Zentra took the request to show itself: this one ends. Otherwise the
/// listener to keep, or `Some(None)` when the port belongs to some other program.
pub fn claim(port: u16) -> Option<Option<TcpListener>> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    match TcpListener::bind(addr) {
        Ok(listener) => Some(Some(listener)),
        Err(_) => (!ask(addr)).then_some(None),
    }
}

/// The same for a process that a closing Zentra started: waits for that one to end, without
/// asking it to show itself.
pub fn claim_after(port: u16, wait: Duration) -> Option<Option<TcpListener>> {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if let Ok(listener) = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))) {
            return Some(Some(listener));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    claim(port)
}

fn ask(addr: SocketAddr) -> bool {
    let wait = Duration::from_secs(2);
    let talk = || -> std::io::Result<String> {
        let mut stream = TcpStream::connect_timeout(&addr, wait)?;
        stream.set_read_timeout(Some(wait))?;
        stream.write_all(ASK.as_bytes())?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(answer)
    };
    talk().is_ok_and(|a| a == ANSWER)
}

/// Keeps the listener for [`subscription`].
pub fn keep(listener: TcpListener) {
    let _ = LISTENER.set(listener);
}

/// Waits for the next second start on `listener` and answers it.
pub fn answer(listener: &TcpListener) -> std::io::Result<bool> {
    let (mut stream, _) = listener.accept()?;
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let asked = line == ASK;
    if asked {
        stream.write_all(ANSWER.as_bytes())?;
    }
    Ok(asked)
}

/// One event per second start.
pub fn subscription() -> Option<Subscription<()>> {
    LISTENER.get()?;
    Some(Subscription::run(|| {
        iced::stream::channel(4, async move |mut output| {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            // A thread of its own: it sleeps in `accept` until someone starts Zentra again.
            if let Some(listener) = LISTENER.get().and_then(|l| l.try_clone().ok()) {
                std::thread::spawn(move || {
                    loop {
                        match answer(&listener) {
                            Ok(true) if tx.blocking_send(()).is_err() => return,
                            Ok(_) => {}
                            Err(_) => std::thread::sleep(Duration::from_millis(200)),
                        }
                    }
                });
            }
            while rx.recv().await.is_some() {
                if output.send(()).await.is_err() {
                    return;
                }
            }
        })
    }))
}
