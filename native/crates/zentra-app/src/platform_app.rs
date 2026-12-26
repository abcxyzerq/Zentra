//! The platform the app runs on: where its data lives, the saved choice and the rule at start.

use std::path::{Path, PathBuf};

use iced::Task;
use zentra_backend::storage::PresetStore;
use zentra_workspace::platform::Platform;

use super::i18n::msg;
use super::import_app::{self, ImportDialog};
use super::old_data;
use super::persist::WORKSPACE_KEY;
use super::tabs_app::TOOLS;
use super::{App, Doc};

/// Holds the id of the last platform.
pub const PLATFORM_KEY: &str = "zentra.platform";

/// Where the files go. `None` never touches the disk.
#[derive(Debug, Clone, Default)]
pub struct Dirs {
    /// Shared by every platform.
    pub root: Option<PathBuf>,
    pub platform: Option<PathBuf>,
}

impl Dirs {
    /// Forex/CFD keeps the root itself: that is where its files were before there were platforms.
    pub fn new(root: Option<PathBuf>, platform: Platform) -> Dirs {
        let own = match platform {
            Platform::Forex => root.clone(),
            other => root.as_ref().map(|r| r.join("platforms").join(other.id())),
        };
        Dirs { root, platform: own }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Open(Platform),
    Pick,
}

/// `has_data`: the root holds a workspace or a journal, so its owner traded Forex/CFD here.
pub fn decide(saved: Result<Option<String>, String>, has_data: bool) -> Start {
    match saved {
        Ok(None) if has_data => Start::Open(Platform::Forex),
        Ok(Some(id)) => Platform::from_id(&id).filter(|p| p.available()).map_or(Start::Pick, Start::Open),
        Ok(None) | Err(_) => Start::Pick,
    }
}

// Not a `TextFile`: after a failed read that one skips every write and still answers `Ok`.
pub fn read_choice(root: &Path) -> Result<Option<String>, String> {
    PresetStore::new(root).read(PLATFORM_KEY)
}

pub fn write_choice(root: &Path, platform: Platform) -> Result<(), String> {
    PresetStore::new(root)
        .write(PLATFORM_KEY, platform.id())
        .map_err(|e| format!("{}: {e}", msg("platform.save", "Could not save the platform")))
}

pub struct Begin {
    pub start: Start,
    pub imported: Option<ImportDialog>,
    /// Why the choice could not be saved.
    pub error: Option<String>,
}

/// What a live run opens. The old Zentra's data is taken over first: it makes its owner a
/// Forex/CFD user, even when the import fails.
pub fn begin(root: &Path, old: Option<&Path>, forced: Option<Platform>) -> Begin {
    let saved = match forced {
        Some(p) => Ok(Some(p.id().to_string())),
        None => read_choice(root),
    };
    let forex = match &saved {
        Ok(None) => true,
        Ok(Some(id)) => Platform::from_id(id) == Some(Platform::Forex),
        Err(_) => false,
    };
    let imported = forex.then(|| import_app::prepare(root, old)).flatten();
    let first = matches!(saved, Ok(None));
    let start = decide(saved, imported.is_some() || !old_data::is_new(root));
    let error = match start {
        Start::Open(p) if first => write_choice(root, p).err(),
        _ => None,
    };
    Begin { start, imported, error }
}

/// What the interface calls a platform.
pub fn name(platform: Platform) -> &'static str {
    match platform {
        Platform::Forex => msg("platform.forex", "Forex/CFD"),
        Platform::Futures => msg("platform.futures", "Futures"),
        Platform::Crypto => msg("platform.crypto", "Crypto"),
    }
}

/// Where its prices come from.
pub fn source(platform: Platform) -> &'static str {
    match platform {
        Platform::Forex => "MetaTrader 5",
        Platform::Futures => msg("platform.later", "Coming later"),
        Platform::Crypto => "Binance",
    }
}

/// What the page for the first start sends.
#[derive(Debug, Clone, Copy)]
pub enum PickMsg {
    Choose(Platform),
    Key(PickKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKey {
    Next,
    Back,
    Open,
}

#[derive(Debug, Clone)]
pub enum PlatformMsg {
    Ask(Platform),
    /// Yes to the question about live strategies.
    Confirm,
    Cancel,
}

/// Starts this program again. The new process waits until this one has ended.
pub fn relaunch() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe).args(["--live", "--after-switch"]).spawn().map(drop).map_err(|e| e.to_string())
}

/// Gives the platform about to open the look of the one on screen. Its workspace is left alone
/// when it cannot be read completely.
fn carry_look(root: &Path, to: Platform, from: &Doc) -> Result<(), String> {
    let Some(dir) = Dirs::new(Some(root.to_path_buf()), to).platform else { return Ok(()) };
    let store = PresetStore::new(dir);
    let Ok(raw) = store.read(WORKSPACE_KEY) else { return Ok(()) };
    let mut target = Doc::load_for(raw.as_deref(), &TOOLS.map(|t| t.0), to.default_symbol());
    if target.damaged {
        return Ok(());
    }
    target.app.take_look(from);
    store.write(WORKSPACE_KEY, &target.app.save())
}

/// A platform without a readable workspace opens with the look of another one. Its defaults must
/// not travel back over the user's settings with the next switch.
pub(super) fn borrow_look(root: &Path, platform: Platform, doc: &mut Doc) {
    for other in Platform::ALL.into_iter().filter(|p| *p != platform && p.available()) {
        let Some(dir) = Dirs::new(Some(root.to_path_buf()), other).platform else { continue };
        let Ok(Some(raw)) = PresetStore::new(dir).read(WORKSPACE_KEY) else { continue };
        let loaded = Doc::load_for(Some(&raw), &TOOLS.map(|t| t.0), other.default_symbol());
        if !loaded.damaged {
            return doc.take_look(&loaded.app);
        }
    }
}

impl App {
    pub(super) fn update_platform(&mut self, m: PlatformMsg) -> Task<super::Message> {
        let to = match m {
            PlatformMsg::Cancel => {
                self.platform_ask = None;
                return Task::none();
            }
            PlatformMsg::Confirm => self.platform_ask.take().map(|a| (a.0, true)),
            PlatformMsg::Ask(p) => {
                self.menu = None;
                Some((p, false))
            }
        };
        let Some((to, confirmed)) = to.filter(|(p, _)| *p != self.platform && p.available() && !self.switching) else { return Task::none() };
        let Some(root) = self.data_dir.clone() else { return Task::none() };
        if self.trading.waiting() || !self.strategies.sending.is_empty() {
            self.last_error = Some(msg("platform.wait", "Wait for the order to finish.").into());
            return Task::none();
        }
        let live = self.strategies.runner.list().len();
        if live > 0 && !confirmed {
            self.platform_ask = Some((to, live));
            return Task::none();
        }
        self.switching = true;
        if let Err(e) = self.switch_to(&root, to) {
            self.switching = false;
            self.last_error = Some(e);
            return Task::none();
        }
        iced::exit()
    }

    fn switch_to(&mut self, root: &Path, to: Platform) -> Result<(), String> {
        if !self.save_all() {
            return Err(self.last_error.take().unwrap_or_default());
        }
        carry_look(root, to, &self.doc)?;
        write_choice(root, to)?;
        (self.relaunch)().map_err(|e| {
            let back = write_choice(root, self.platform).err().map_or(String::new(), |e| format!(" {e}"));
            format!("{}: {e}{back}", msg("platform.restart", "Zentra could not start again"))
        })
    }
}
