//! The two things fetched from the internet, through the system's `curl` as Zentra does: the
//! news calendar and the Telegram bot. Both block: call them from a worker thread.

use std::io::Write;
use std::process::{Command, Stdio};

use zentra_trading::telegram::{Request, find_chat, get_updates, parse_updates, send_message, token_ok};

const CALENDAR: &str = "https://nfs.faireconomy.media/ff_calendar_thisweek.json";

fn run(mut command: Command, input: &str) -> Result<String, String> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| format!("curl: {e}"))?;
    // Dropped at once, which ends the input.
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).map_err(|e| format!("curl: {e}"))?;
    }
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

pub fn calendar(program: &str) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(["-sSfL", "--max-time", "20", "--max-filesize", "10485760", CALENDAR]);
    run(command, "")
}

/// A `curl --config` file: the address, which holds the token, and the form fields.
fn config(token: &str, request: &Request) -> String {
    let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
    let mut out = format!("url = \"https://api.telegram.org/bot{token}/{}\"\n", request.method);
    for (name, value) in &request.fields {
        out.push_str(&format!("data-urlencode = \"{name}={}\"\n", quoted(value)));
    }
    out
}

/// One Bot API call. The token goes to curl's input, never its command line, and is struck out
/// of any error.
fn call(program: &str, token: &str, request: &Request) -> Result<String, String> {
    // The token becomes part of a line of the config.
    if !token_ok(token) {
        return Err("Telegram: not a bot token".into());
    }
    let mut command = Command::new(program);
    command.args(["-sS", "--max-time", "40", "--config", "-"]);
    run(command, &config(token, request)).map_err(|e| e.replace(token, "***"))
}

/// Sends `text` to the chat, or to the chat that last wrote to the bot.
pub fn telegram(program: &str, token: &str, chat: &str, text: &str) -> Result<(), String> {
    let chat = if chat.is_empty() {
        let updates = parse_updates(&call(program, token, &get_updates(0))?)?;
        find_chat(&updates).ok_or("Telegram: send the bot a message first")?
    } else {
        chat.to_string()
    };
    parse_updates_ok(&call(program, token, &send_message(&chat, text))?)
}

fn parse_updates_ok(body: &str) -> Result<(), String> {
    let reply: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if reply["ok"] == true {
        return Ok(());
    }
    Err(reply["description"].as_str().unwrap_or("Telegram refused the request").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_travels_by_input_and_stays_out_of_errors() {
        let token = "12:secret_key";
        let text = config(token, &send_message("5", "a \"b\"\nc"));
        assert!(text.starts_with("url = \"https://api.telegram.org/bot12:secret_key/sendMessage\"\n"));
        assert!(text.contains("data-urlencode = \"text=a \\\"b\\\"\\nc\""));
        // `sort` stands in for curl: it hands back what it was fed.
        let sorted = run(Command::new("sort"), "bravo line\r\nalpha line\r\n").expect("sort runs");
        assert_eq!(sorted.lines().collect::<Vec<_>>(), ["alpha line", "bravo line"], "{sorted:?}");
        for bad in [call("no-such-program-zentra", token, &get_updates(0)), call("sort", token, &get_updates(0))] {
            assert!(bad.is_err_and(|e| !e.contains("secret_key")));
        }
        assert!(call("sort", "12:a\"\nurl = x", &get_updates(0)).is_err());
    }
}
