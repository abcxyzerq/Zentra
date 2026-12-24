//! Fill sounds and system notifications, through a hidden Windows PowerShell: no audio crate.
//! Text reaches the script in environment variables, never as part of it.

use std::process::{Command, Stdio};

/// Empty bytes where the build had no file for a sound (see `build.rs`).
const CLIPS: [(&str, &[u8]); 9] = include!(concat!(env!("OUT_DIR"), "/clips.rs"));

const PLAY: &str = "Add-Type -AssemblyName PresentationCore; $p = New-Object System.Windows.Media.MediaPlayer; \
$p.Open([uri]$env:ZENTRA_SOUND); $p.Volume = [double]$env:ZENTRA_VOLUME; $p.Play(); Start-Sleep -Seconds 4";

const NOTIFY: &str = "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
$n = New-Object System.Windows.Forms.NotifyIcon; $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; \
$n.ShowBalloonTip(5000, $env:ZENTRA_TITLE, $env:ZENTRA_BODY, 'None'); Start-Sleep -Seconds 6; $n.Dispose()";

fn run(script: &str, vars: &[(&str, &str)]) {
    let mut command = Command::new("powershell");
    command
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (key, value) in vars {
        command.env(key, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        command.creation_flags(0x0800_0000);
    }
    let _ = command.spawn();
}

/// `volume` is 0 to 100.
pub fn play(id: &str, volume: f64) {
    let Some((id, bytes)) = CLIPS.iter().find(|c| c.0 == id) else { return };
    let path = if bytes.is_empty() {
        // Windows' own sound stands in.
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("Media/notify.wav")
    } else {
        let path = std::env::temp_dir().join(format!("zentra-{id}.mp3"));
        if std::fs::metadata(&path).map_or(true, |m| m.len() != bytes.len() as u64) && std::fs::write(&path, bytes).is_err() {
            return;
        }
        path
    };
    let volume = (volume / 100.0).clamp(0.0, 1.0).to_string();
    run(PLAY, &[("ZENTRA_SOUND", &path.to_string_lossy()), ("ZENTRA_VOLUME", &volume)]);
}

pub fn notify(title: &str, body: &str) {
    run(NOTIFY, &[("ZENTRA_TITLE", title), ("ZENTRA_BODY", body)]);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_sound_offered_has_a_clip() {
        for (id, _) in zentra_trading::settings::SOUNDS {
            assert!(super::CLIPS.iter().any(|c| c.0 == id && (c.1.is_empty() || c.1.starts_with(b"ID3") || c.1.first() == Some(&0xff))), "{id}");
        }
    }
}
