//! What the program shows: the app, or before the first one the page that asks for the platform.
//! While that page is open there is no feed, no relay and no store.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::keyboard::{self, key::Named};
use iced::{Element, Subscription, Task, Theme, window};
use zentra_chart::ChartPalette;
use zentra_workspace::platform::Platform;

use crate::state::platform_app::{Begin, PickKey, PickMsg, Start, begin, write_choice};
use crate::state::window_frame::{self, Frame, FrameMsg};
use crate::state::{App, LaunchOptions, Message, crash, i18n, instance, save_screenshot};
use crate::theme::zentra_theme;
use crate::ui;

pub enum Root {
    Picker(Picker),
    App(Box<App>),
}

pub struct Picker {
    /// The card the keyboard is on.
    pub focus: Option<Platform>,
    window: window::Id,
    frame: Frame,
    opts: LaunchOptions,
    /// `None` in a picture run.
    root: Option<PathBuf>,
}

impl Root {
    pub fn boot(opts: LaunchOptions) -> (Root, Task<Message>) {
        match App::data_dir(&opts) {
            Some(dir) => {
                crash::install(dir.clone());
                Self::boot_in(dir, zentra_backend::storage::legacy_app_data_dir().as_deref(), opts)
            }
            None if opts.demo_reference && opts.open.as_deref() == Some("platform-picker") => Self::pick(None, opts),
            None => Self::app(App::new_with_options(opts)),
        }
    }

    fn boot_in(root: PathBuf, old: Option<&Path>, opts: LaunchOptions) -> (Root, Task<Message>) {
        let Begin { start, imported, error } = begin(&root, old, opts.platform);
        match start {
            Start::Open(platform) => Self::app(App::open(opts, Some(root), platform, imported, error)),
            Start::Pick => Self::pick(Some(root), opts),
        }
    }

    fn app((app, task): (App, Task<Message>)) -> (Root, Task<Message>) {
        (Root::App(Box::new(app)), task)
    }

    fn pick(root: Option<PathBuf>, opts: LaunchOptions) -> (Root, Task<Message>) {
        i18n::set_language(opts.language.as_deref().unwrap_or("en"));
        let (window, open) = window_frame::open(window_frame::settings(true, root.is_some()));
        let shot = if opts.screenshot_path.is_some() {
            Task::future(tokio::time::sleep(Duration::from_millis(2500))).then(move |()| window::screenshot(window).map(Message::ScreenshotCaptured))
        } else {
            Task::none()
        };
        (Root::Picker(Picker { focus: None, window, frame: Frame::default(), opts, root }), Task::batch([open, shot]))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let picker = match self {
            Root::App(app) => return app.update(message),
            Root::Picker(picker) => picker,
        };
        let chosen = match message {
            Message::Pick(PickMsg::Choose(platform)) => Some(platform),
            Message::Pick(PickMsg::Key(key)) => picker.key(key),
            Message::Frame(id, message) => return picker.frame.update(id, message),
            Message::WindowResized(id, _) => return window::is_maximized(id).map(move |on| Message::Frame(id, FrameMsg::Maximized(on))),
            Message::ShowWindow => return window_frame::show(picker.window),
            Message::WindowCloseRequested(_) => return iced::exit(),
            Message::ScreenshotCaptured(shot) => {
                if let Some(path) = &picker.opts.screenshot_path {
                    save_screenshot(path, &shot);
                }
                return iced::exit();
            }
            _ => None,
        };
        let Some(platform) = chosen.filter(|p| p.available()) else { return Task::none() };
        let unsaved = picker.root.as_deref().and_then(|root| write_choice(root, platform).err());
        let window = picker.window;
        let (app, open) = Self::app(App::open(picker.opts.clone(), picker.root.take(), platform, None, unsaved));
        *self = app;
        Task::batch([open, window::close(window)])
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        match self {
            Root::App(app) => ui::view(app, id),
            Root::Picker(p) => ui::platform_view::picker(p.focus, id, p.frame.maximized, ChartPalette::dark()),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if let Root::App(app) = self {
            return app.subscription();
        }
        let keys = iced::event::listen_with(|event, _, _| {
            let iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(named), modifiers, .. }) = event else { return None };
            let key = match named {
                Named::Tab if modifiers.shift() => PickKey::Back,
                Named::Tab => PickKey::Next,
                Named::Enter => PickKey::Open,
                _ => return None,
            };
            Some(Message::Pick(PickMsg::Key(key)))
        });
        let shown = instance::subscription().map(|s| s.map(|()| Message::ShowWindow));
        Subscription::batch(window_frame::events().into_iter().chain([keys]).chain(shown))
    }

    pub fn theme(&self, id: window::Id) -> Theme {
        match self {
            Root::App(app) => app.theme(id),
            Root::Picker(_) => zentra_theme(ChartPalette::dark(), true),
        }
    }

    pub fn title(&self, id: window::Id) -> String {
        match self {
            Root::App(app) => app.title(id),
            Root::Picker(_) => "Zentra".into(),
        }
    }
}

impl Picker {
    /// The card that Enter opens; Tab moves between those that can be chosen.
    fn key(&mut self, key: PickKey) -> Option<Platform> {
        if key == PickKey::Open {
            return self.focus;
        }
        let open: Vec<Platform> = Platform::ALL.into_iter().filter(|p| p.available()).collect();
        let at = open.iter().position(|p| Some(*p) == self.focus);
        self.focus = Some(open[match (at, key) {
            (None, PickKey::Back) => open.len() - 1,
            (None, _) => 0,
            (Some(i), PickKey::Back) => (i + open.len() - 1) % open.len(),
            (Some(i), _) => (i + 1) % open.len(),
        }]);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::platform_app::read_choice;
    use crate::state::script_store::new_id;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zentra-root-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn picker(root: &Path) -> Root {
        Root::boot_in(root.to_path_buf(), None, LaunchOptions::default()).0
    }

    fn pick(root: &mut Root, message: PickMsg) {
        let _ = root.update(Message::Pick(message));
    }

    fn focus(root: &Root) -> Option<Platform> {
        let Root::Picker(p) = root else { panic!("the picker is gone") };
        p.focus
    }

    #[test]
    fn a_new_user_gets_the_picker() {
        let dir = folder();
        assert!(matches!(picker(&dir), Root::Picker(_)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn choosing_opens_that_platform() {
        let dir = folder();
        let mut root = picker(&dir);
        pick(&mut root, PickMsg::Choose(Platform::Crypto));
        let Root::App(app) = &root else { panic!("still the picker") };
        assert_eq!((app.platform, &app.last_error), (Platform::Crypto, &None));
        assert_eq!(read_choice(&dir).unwrap().as_deref(), Some("crypto"));
        // The second press of a double click changes nothing.
        pick(&mut root, PickMsg::Choose(Platform::Forex));
        assert!(matches!(&root, Root::App(app) if app.platform == Platform::Crypto));
        assert!(matches!(picker(&dir), Root::App(app) if app.platform == Platform::Crypto), "the next start does not ask");
    }

    #[test]
    fn futures_cannot_be_chosen() {
        let dir = folder();
        let mut root = picker(&dir);
        pick(&mut root, PickMsg::Choose(Platform::Futures));
        assert!(matches!(root, Root::Picker(_)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn the_keyboard_walks_the_open_cards() {
        let mut root = picker(&folder());
        pick(&mut root, PickMsg::Key(PickKey::Open));
        assert_eq!(focus(&root), None);
        for want in [Platform::Forex, Platform::Crypto, Platform::Forex] {
            pick(&mut root, PickMsg::Key(PickKey::Next));
            assert_eq!(focus(&root), Some(want));
        }
        pick(&mut root, PickMsg::Key(PickKey::Back));
        assert_eq!(focus(&root), Some(Platform::Crypto));
        pick(&mut root, PickMsg::Key(PickKey::Open));
        assert!(matches!(&root, Root::App(app) if app.platform == Platform::Crypto));
    }

    #[test]
    fn a_choice_that_cannot_be_saved_still_opens() {
        let dir = folder();
        std::fs::create_dir_all(dir.join("presets/zentra.platform.json")).unwrap();
        let mut root = picker(&dir);
        pick(&mut root, PickMsg::Choose(Platform::Crypto));
        assert!(matches!(&root, Root::App(app) if app.platform == Platform::Crypto && app.last_error.is_some()));
    }

    #[test]
    fn a_second_start_shows_the_picker() {
        let mut root = picker(&folder());
        let task = root.update(Message::ShowWindow);
        assert_eq!(task.units(), 2, "back from the taskbar, and to the front");
        assert!(matches!(root, Root::Picker(_)));
    }
}
