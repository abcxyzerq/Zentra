//! The code editor's text: a small JavaScript highlighter, the keys, and its own history.

use std::ops::Range;

use iced::advanced::text::highlighter::Highlighter;
use iced::widget::text_editor::{Action, Binding, Content, Cursor, Edit, KeyPress, Motion, Position, Status};
use iced::{Color, keyboard};

pub const LINE: f32 = 20.0;
pub const SIZE: f32 = 12.5;
/// The width of one character of the mono font at `SIZE`.
pub const CHAR: f32 = 7.5;
/// Steps of undo kept.
const HISTORY: usize = 200;
const INDENT: &str = "    ";

pub const SCROLL_ID: &str = "script-scroll";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Keyword,
    Str,
    Number,
    Comment,
    Name,
    Punct,
}

/// What a line starts inside of.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum State {
    #[default]
    Code,
    Comment,
    Template,
}

const KEYWORDS: [&str; 35] = [
    "async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "export", "extends", "finally", "for", "function", "if", "import", "in", "instanceof", "let",
    "new", "of", "return", "static", "switch", "throw", "try", "typeof", "var", "void", "while", "with", "yield",
];

/// Byte ranges and inks of one line, and the state the next line starts in. A `/` is read as an
/// operator: shortcut: a regular expression holding a quote colours the rest of its line as a string.
pub fn tokens(line: &str, start: State) -> (Vec<(Range<usize>, Ink)>, State) {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut state = start;
    while i < b.len() {
        let from = i;
        match state {
            State::Comment => {
                i = line[i..].find("*/").map_or(b.len(), |at| i + at + 2);
                if line[from..i].ends_with("*/") {
                    state = State::Code;
                }
                out.push((from..i, Ink::Comment));
                continue;
            }
            State::Template => {
                let (end, closed) = quoted(b, i, b'`');
                i = end;
                if closed {
                    state = State::Code;
                }
                out.push((from..i, Ink::Str));
                continue;
            }
            State::Code => {}
        }
        let c = b[i];
        if b[i..].starts_with(b"//") {
            out.push((i..b.len(), Ink::Comment));
            break;
        }
        if b[i..].starts_with(b"/*") {
            state = State::Comment;
            i += 2;
            let end = line[i..].find("*/").map(|at| i + at + 2);
            if end.is_some() {
                state = State::Code;
            }
            i = end.unwrap_or(b.len());
            out.push((from..i, Ink::Comment));
        } else if c == b'`' {
            let (end, closed) = quoted(b, i + 1, c);
            i = end;
            if !closed {
                state = State::Template;
            }
            out.push((from..i, Ink::Str));
        } else if c == b'"' || c == b'\'' {
            i = quoted(b, i + 1, c).0;
            out.push((from..i, Ink::Str));
        } else if c.is_ascii_digit() {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            out.push((from..i, Ink::Number));
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || !c.is_ascii() {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' || !b[i].is_ascii()) {
                i += 1;
            }
            let ink = match &line[from..i] {
                "true" | "false" | "null" | "undefined" => Ink::Number,
                w if KEYWORDS.contains(&w) => Ink::Keyword,
                _ => Ink::Name,
            };
            out.push((from..i, ink));
        } else {
            i += 1;
            if !c.is_ascii_whitespace() {
                out.push((from..i, Ink::Punct));
            }
        }
    }
    (out, state)
}

/// The end of a string opened before `i`, and whether its closing quote is on this line.
fn quoted(b: &[u8], mut i: usize, quote: u8) -> (usize, bool) {
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
        } else if b[i] == quote {
            return (i + 1, true);
        } else {
            i += 1;
        }
    }
    (b.len(), false)
}

/// The editor's inks, in the order of [`Ink`].
#[derive(Debug, Clone, PartialEq)]
pub struct Inks(pub [Color; 6]);

pub struct Js {
    inks: Inks,
    /// The state each line starts in, up to the next one to do.
    states: Vec<State>,
    current: usize,
}

impl Highlighter for Js {
    type Settings = Inks;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(inks: &Inks) -> Self {
        Js { inks: inks.clone(), states: vec![State::Code], current: 0 }
    }

    fn update(&mut self, inks: &Inks) {
        *self = Js::new(inks);
    }

    fn change_line(&mut self, line: usize) {
        self.current = self.current.min(line).min(self.states.len() - 1);
        self.states.truncate(self.current + 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let (found, next) = tokens(line, self.states.get(self.current).copied().unwrap_or_default());
        self.states.truncate(self.current + 1);
        self.states.push(next);
        self.current += 1;
        found.into_iter().map(|(r, ink)| (r, self.inks.0[ink as usize])).collect::<Vec<_>>().into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditorMsg {
    Action(Action),
    Undo,
    Redo,
    Indent { back: bool },
    Newline,
}

#[derive(Clone)]
struct Snapshot {
    text: String,
    cursor: Position,
}

/// The text being edited.
pub struct Editor {
    pub content: Content,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Characters typed one after another are one step of undo.
    typing: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new("")
    }
}

impl Editor {
    pub fn new(code: &str) -> Self {
        Editor { content: Content::with_text(&code.replace("\r\n", "\n")), undo: Vec::new(), redo: Vec::new(), typing: false }
    }

    pub fn text(&self) -> String {
        self.content.lines().map(|l| l.text.into_owned()).collect::<Vec<_>>().join("\n")
    }

    /// The cursor's line, counted from 0.
    pub fn line(&self) -> usize {
        self.content.cursor().position.line
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text(), cursor: self.content.cursor().position }
    }

    fn restore(&mut self, s: Snapshot) {
        self.content = Content::with_text(&s.text);
        self.content.move_to(Cursor { position: s.cursor, selection: None });
    }

    /// Keeps the state before an edit.
    fn keep(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Applies one message; true when the text changed.
    pub fn update(&mut self, msg: EditorMsg) -> bool {
        match msg {
            EditorMsg::Action(Action::Edit(edit)) => {
                let typed = matches!(edit, Edit::Insert(c) if !c.is_whitespace());
                if !(typed && self.typing) {
                    self.keep();
                }
                self.typing = typed;
                self.content.perform(Action::Edit(edit));
                true
            }
            EditorMsg::Action(action) => {
                if !matches!(action, Action::Scroll { .. }) {
                    self.typing = false;
                    self.content.perform(action);
                }
                false
            }
            EditorMsg::Undo | EditorMsg::Redo => {
                self.typing = false;
                let back = msg == EditorMsg::Undo;
                let Some(to) = (if back { &mut self.undo } else { &mut self.redo }).pop() else { return false };
                let now = self.snapshot();
                if back { &mut self.redo } else { &mut self.undo }.push(now);
                self.restore(to);
                true
            }
            EditorMsg::Newline => {
                self.typing = false;
                self.keep();
                let cursor = self.content.cursor();
                let before: String = self.content.line(cursor.position.line).map(|l| l.text.chars().take_while(|_| true).collect()).unwrap_or_default();
                let before = before.get(..cursor.position.column.min(before.len())).unwrap_or(&before);
                let mut indent: String = before.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                if before.trim_end().ends_with(['{', '(', '[']) {
                    indent.push_str(INDENT);
                }
                self.content.perform(Action::Edit(Edit::Enter));
                if !indent.is_empty() {
                    self.content.perform(Action::Edit(Edit::Paste(indent.into())));
                }
                true
            }
            EditorMsg::Indent { back } => {
                self.typing = false;
                let cursor = self.content.cursor();
                if !back && cursor.selection.is_none() {
                    self.keep();
                    self.content.perform(Action::Edit(Edit::Paste(INDENT.to_string().into())));
                    return true;
                }
                let (a, b) = (cursor.position.line, cursor.selection.map_or(cursor.position.line, |s| s.line));
                let mut lines: Vec<String> = self.content.lines().map(|l| l.text.into_owned()).collect();
                let range = a.min(b)..=a.max(b).min(lines.len().saturating_sub(1));
                let mut moved = 0isize;
                for n in range {
                    let line = &mut lines[n];
                    let change = if back {
                        let cut = line.bytes().take(INDENT.len()).take_while(|c| *c == b' ').count();
                        line.drain(..cut);
                        -(cut as isize)
                    } else {
                        line.insert_str(0, INDENT);
                        INDENT.len() as isize
                    };
                    if n == cursor.position.line {
                        moved = change;
                    }
                }
                let text = lines.join("\n");
                if text == self.text() {
                    return false;
                }
                self.keep();
                let column = cursor.position.column.saturating_add_signed(moved);
                self.restore(Snapshot { text, cursor: Position { line: cursor.position.line, column } });
                true
            }
        }
    }
}

pub fn binding<M: Clone>(press: KeyPress, content: &Content, on: &impl Fn(EditorMsg) -> M, save: &M, run: &M) -> Option<Binding<M>> {
    if !matches!(press.status, Status::Focused { .. }) {
        return Binding::from_key_press(press);
    }
    let shift = press.modifiers.shift();
    if press.modifiers.command() && !press.modifiers.alt() {
        match press.key.to_latin(press.physical_key) {
            Some('s') => return Some(Binding::Custom(save.clone())),
            Some('z') => return Some(Binding::Custom(on(if shift { EditorMsg::Redo } else { EditorMsg::Undo }))),
            Some('y') => return Some(Binding::Custom(on(EditorMsg::Redo))),
            _ => {}
        }
        if press.key == keyboard::Key::Named(keyboard::key::Named::Enter) {
            return Some(Binding::Custom(run.clone()));
        }
    }
    match press.key {
        keyboard::Key::Named(keyboard::key::Named::Tab) => Some(Binding::Custom(on(EditorMsg::Indent { back: shift }))),
        keyboard::Key::Named(keyboard::key::Named::Enter) => Some(Binding::Custom(on(EditorMsg::Newline))),
        keyboard::Key::Named(keyboard::key::Named::Home) if press.modifiers.command() => Some(Binding::Move(Motion::DocumentStart)),
        _ => crate::icons::controls::editor_keys(press, content),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_strings_templates_and_comments_do_not_break_the_highlighter() {
        for line in ["'abc", "\"a\\", "`x ${", "/* open", "a = 'é\\", "// done", "/", "\\", "`"] {
            let (found, _) = tokens(line, State::Code);
            for (r, _) in found {
                assert!(line.get(r).is_some(), "{line}");
            }
        }
        assert_eq!(tokens("`a", State::Code).1, State::Template);
        assert_eq!(tokens("b` + 1", State::Template).1, State::Code);
        assert_eq!(tokens("/* a", State::Code).1, State::Comment);
        assert_eq!(tokens("*/ const x", State::Comment).0[1], (3..8, Ink::Keyword));
        assert_eq!(tokens("'a", State::Code).1, State::Code);
        let mut js = Js::new(&Inks([Color::BLACK; 6]));
        let _ = js.highlight_line("`a");
        let _ = js.highlight_line("b`");
        js.change_line(7);
        js.change_line(0);
        assert_eq!(js.current_line(), 0);
    }

    #[test]
    fn typing_is_undone_by_the_word_and_tab_indents() {
        let mut e = Editor::new("a {");
        let act = |e: &mut Editor, a| e.update(EditorMsg::Action(a));
        act(&mut e, Action::Move(Motion::End));
        assert!(e.update(EditorMsg::Newline));
        assert_eq!(e.text(), "a {\n    ");
        for c in "xy".chars() {
            act(&mut e, Action::Edit(Edit::Insert(c)));
        }
        e.update(EditorMsg::Undo);
        assert_eq!(e.text(), "a {\n    ");
        e.update(EditorMsg::Redo);
        assert_eq!(e.text(), "a {\n    xy");
        e.update(EditorMsg::Indent { back: true });
        assert_eq!(e.text(), "a {\nxy");
    }
}
