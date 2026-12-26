//! The import from the old Zentra: at the first live start, and from Settings > Advanced.

use std::path::Path;

use zentra_workspace::platform::Platform;

use super::dialogs::Dialog;
use super::i18n::msg;
use super::old_data::{self, Report};
use super::App;

#[derive(Debug, Clone, PartialEq)]
pub enum ImportDialog {
    /// The question before anything happens.
    Ask,
    /// Built; it takes effect when Zentra starts again.
    Ready(Report),
    /// Taken over at the first start.
    Done(Report),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum ImportMsg {
    Ask,
    Confirm,
    Close,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Before the app opens its data: finishes a waiting import, and on a first start takes over
/// today's data. Returns what to tell the user.
pub fn prepare(native: &Path, old: Option<&Path>) -> Option<ImportDialog> {
    let failed = |e: String| Some(ImportDialog::Failed(e));
    match old_data::apply_pending(native, now_ms()) {
        Ok(true) => return None,
        Ok(false) => {}
        Err(e) => return failed(e),
    }
    let old = old.filter(|o| old_data::is_new(native) && old_data::has_data(o))?;
    // An earlier plain copy may have left files here: they are kept aside before the import.
    let built = old_data::backup(native, now_ms())
        .and_then(|_| old_data::stage(old, native))
        .and_then(|report| old_data::apply_pending(native, now_ms()).map(|_| report));
    match built {
        Ok(report) => Some(ImportDialog::Done(report)),
        Err(e) => failed(e),
    }
}

impl App {
    /// Whether this run has both a data folder and the old Zentra to import from. That one only
    /// knew MetaTrader 5.
    pub fn can_import(&self) -> bool {
        self.platform == Platform::Forex && self.data_dir.is_some() && self.old_dir.as_deref().is_some_and(old_data::has_data)
    }

    pub(super) fn update_import(&mut self, m: ImportMsg) {
        match m {
            ImportMsg::Ask => {
                if self.can_import() {
                    self.dialog = Some(Dialog::Import(ImportDialog::Ask));
                } else {
                    self.notice = Some(msg("import.none", "There is no data of the old Zentra to import.").into());
                }
            }
            ImportMsg::Confirm => {
                if !matches!(self.dialog, Some(Dialog::Import(ImportDialog::Ask))) {
                    return;
                }
                let (Some(native), Some(old)) = (self.data_dir.clone(), self.old_dir.clone()) else { return };
                // What is on screen is saved first, so the backup holds it.
                self.commit_drawings();
                self.save_drawings();
                let _ = self.workspace_file.write(&self.doc.save());
                self.journal.save_now();
                let built = old_data::backup(&native, now_ms()).and_then(|_| old_data::stage(&old, &native));
                self.dialog = Some(Dialog::Import(match built {
                    Ok(report) => ImportDialog::Ready(report),
                    Err(e) => ImportDialog::Failed(e),
                }));
            }
            ImportMsg::Close => self.dialog = None,
        }
    }
}

/// What has no native place, as lines `name × count`.
pub fn lines(report: &Report) -> Vec<String> {
    let kind = |k: &str| match k {
        "setting" => msg("import.lost.setting", "Chart setting"),
        "drawing" => msg("import.lost.drawing", "Drawing kind"),
        "drawing_option" => msg("import.lost.drawing_option", "Drawing option"),
        "drawing_pane" => msg("import.lost.drawing_pane", "Drawing in an indicator pane"),
        "tab_drawing" => msg("import.lost.tab_drawing", "Older drawing copy in a saved tab"),
        "indicator" => msg("import.lost.indicator", "Indicator"),
        "indicator_input" => msg("import.lost.indicator_input", "Indicator setting"),
        "script_indicator" => msg("import.lost.script_indicator", "Script on a chart"),
        "favorite_tool" => msg("import.lost.favorite_tool", "Starred drawing tool"),
        "timeframeFavorites" => msg("import.lost.timeframes", "Starred timeframe"),
        "indicatorFavorites" => msg("import.lost.indicators", "Starred indicator"),
        "chart_type" => msg("import.lost.chart_type", "Chart type"),
        "shortcut" => msg("import.lost.shortcut", "Shortcut"),
        "tool_tab" => msg("import.lost.tool_tab", "Tool tab"),
        "live_run" => msg("import.lost.live_run", "Running strategy (not restarted)"),
        _ => msg("import.lost.key", "Saved entry"),
    };
    report.lost.iter().map(|(k, name, n)| format!("{}: {name} × {n}", kind(k))).collect()
}
