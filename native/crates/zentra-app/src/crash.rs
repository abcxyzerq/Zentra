//! A crash leaves a report in the data folder: time, version, message and backtrace, without
//! the user's paths or anything that could be account data. The next start names it once.

use std::path::Path;

use zentra_backend::storage::atomic_write;

const REPORT: &str = "crash.txt";

/// The panic message without quoted text, structures or long numbers, which could be the
/// account's.
pub fn scrub_message(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default();
    let cut = line.find(['{', '"', '\'', '`', '(', '[']).map_or(line, |at| &line[..at]);
    let mut out = String::new();
    let mut digits = String::new();
    for c in cut.chars().take(200).chain([' ']) {
        if c.is_ascii_digit() || (c == '.' && !digits.is_empty()) {
            digits.push(c);
            continue;
        }
        if digits.len() > 3 {
            out.push('#');
        } else {
            out.push_str(&digits);
        }
        digits.clear();
        out.push(c);
    }
    out.trim_end().to_string()
}

/// Backtrace lines with the user's folders cut off the file paths.
pub fn scrub_paths(trace: &str) -> String {
    trace
        .lines()
        .map(|line| match line.trim_start().strip_prefix("at ") {
            Some(path) => {
                // The last few parts name the file; the rest is where this machine keeps it.
                let parts: Vec<&str> = path.split(['/', '\\']).collect();
                format!("      at {}", parts[parts.len().saturating_sub(3)..].join("/"))
            }
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn write_report(dir: &Path, message: &str, trace: &str, now_ms: i64) {
    let text = format!(
        "time: {} UTC\nversion: {}\nmessage: {}\n\n{}\n",
        super::old_data::stamp(now_ms),
        env!("CARGO_PKG_VERSION"),
        scrub_message(message),
        scrub_paths(trace),
    );
    let _ = atomic_write(&dir.join(REPORT), text.as_bytes());
}

/// Writes a report to `dir` for any panic from now on.
pub fn install(dir: std::path::PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        let at = info.location().map_or_else(String::new, |l| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or_default(), l.line()));
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        write_report(&dir, message.unwrap_or("panic"), &format!("at {at}\n{trace}"), now);
        before(info);
    }));
}

/// The report of the last run, renamed so that it is named only once.
pub fn take_report(dir: &Path) -> Option<String> {
    let new = dir.join(REPORT);
    let time = std::fs::metadata(&new).ok()?.modified().ok()?;
    let ms = time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    let name = format!("crash-{}.txt", super::old_data::stamp(ms));
    std::fs::rename(&new, dir.join(&name)).ok()?;
    Some(name)
}
