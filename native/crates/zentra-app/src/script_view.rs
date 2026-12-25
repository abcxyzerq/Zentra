//! The Script panel: header, code editor with line numbers, status line, the title menu, its
//! questions, and the "My scripts" list of the Indicators dialog.

use iced::advanced::text::highlighter::Format;
use iced::widget::scrollable::Viewport;
use iced::widget::text::Wrapping;
use iced::widget::text_editor::{self, TextEditor};
use iced::widget::{Column, Space, column, container, mouse_area, row, scrollable, stack, text};
use iced::{Alignment, Color, Element, Font, Length, Padding, Point, Size};
use zentra_chart::{ChartPalette, MONO};

use crate::icons::button::{self, button};
use crate::i18n::msg;
use crate::icons::controls::{self, semibold};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::script_editor::{CHAR, Editor, EditorMsg, Inks, Js, LINE, SCROLL_ID, SIZE, binding};
use crate::state::script_panel::{HEADER, Question};
use crate::state::script_store::is_strategy;
use crate::state::study_app;
use crate::state::{App, Message, RightPanel, ScriptMsg};

fn send(m: ScriptMsg) -> Message {
    Message::Script(m)
}

fn rule<'a>(p: ChartPalette) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() })
        .into()
}

fn fill(c: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style { background: Some(c.into()), ..Default::default() }
}

/// The accent over the bright ink, `share` of the accent.
fn mix(a: Color, b: Color, share: f32) -> Color {
    let m = |x: f32, y: f32| x * share + y * (1.0 - share);
    Color::from_rgb(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}

/// The panel, `width` wide.
pub fn panel<'a>(app: &'a App, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let ui = &app.script_ui;
    let current = ui.current.as_deref().and_then(|id| app.scripts.get(id));
    let name = current.map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| msg("script.untitled", "Untitled script").into());
    let dirty = app.script_dirty();
    let strategy = is_strategy(&ui.editor.text());

    let title = button(
        row![text(name).size(13).font(semibold()).color(p.bright).wrapping(Wrapping::None), glyph(&glyphs::CHEVRON, 13.0, p.bright)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .height(26)
    .padding([4, 8])
    .style(controls::face(p, ui.menu.then_some(p.bright.scale_alpha(0.06)), p.bright, Color::TRANSPARENT, 6.0))
    .on_press(send(ScriptMsg::Menu(!ui.menu)));
    let menu = ui.menu.then(|| title_menu(app, p));
    let mut head = row![controls::popover(title, menu, send(ScriptMsg::Menu(false)))].spacing(4).align_y(Alignment::Center);
    if dirty {
        head = head.push(
            container(Space::new().width(7).height(7))
                .style(move |_| container::Style { background: Some(p.accent.into()), border: iced::border::rounded(3.5), ..Default::default() }),
        );
    }
    let here = current.is_some_and(|s| app.scripts_on_chart(&s.id));
    let label = if strategy {
        msg("script.add_strategy", "Add to Strategies")
    } else if here {
        msg("script.update", "Update")
    } else {
        msg("script.add", "Add to chart")
    };
    let save_ink = p.text_muted;
    let run_ink = mix(p.accent, p.bright, 0.7);
    head = head
        .push(Space::new().width(Length::Fill))
        .push(
            button(container(text(msg("script.save", "Save")).size(13)).center_y(Length::Fill))
                .height(30)
                .padding([0, 12])
                .style(controls::face(p, None, save_ink, Color::TRANSPARENT, 6.0))
                .on_press_maybe(dirty.then(|| send(ScriptMsg::Save))),
        )
        .push(
            button(container(text(label).size(13).font(semibold())).center_y(Length::Fill))
                .height(32)
                .padding([0, 13])
                .style(move |_, status| {
                    let alpha = if matches!(status, button::Status::Hovered) { 0.28 } else { 0.18 };
                    button::Style { background: Some(p.accent.scale_alpha(alpha).into()), text_color: run_ink, border: iced::border::rounded(6), ..Default::default() }
                })
                .on_press(send(ScriptMsg::Run)),
        )
        .push(Space::new().width(4));
    let head = if app.front_tool().is_some() { head } else { head
        .push(controls::tip(
            controls::icon_button(if ui.cover { &glyphs::DOCK } else { &glyphs::COVER }, 30.0, 16.0, p.text_muted, false, Some(send(ScriptMsg::Cover)), p),
            msg("script.cover", "Cover the charts"),
            iced::widget::tooltip::Position::Bottom,
            p,
        ))
        .push(controls::icon_button(&glyphs::CROSS, 30.0, 16.0, p.text_muted, false, Some(Message::ToggleRightPanel(RightPanel::Script)), p)) };
    let head = container(head).width(Length::Fill).height(HEADER - 1.0).align_y(Alignment::Center).padding([0, 8]).style(fill(p.over(p.surface)));

    let code = code_view(&ui.editor, width - 1.0, ui.error_line, p);
    let code = container(
        scrollable(code)
            .id(SCROLL_ID)
            .on_scroll(|v: Viewport| send(ScriptMsg::Scrolled(v.absolute_offset().y, v.bounds().height)))
            .direction(controls::scrollbar())
            .style(controls::scroll_style(p))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .height(Length::Fill)
    .style(fill(p.over(p.bg)));

    let keys = msg("script.keys", "Ctrl+S save · Ctrl+Enter run");
    let (status, bad) = ui.status.clone().or_else(|| app.scripts.error.clone().map(|e| (e, true))).unwrap_or_else(|| (keys.into(), false));
    let ink = if bad { p.bear } else { p.text_muted };
    let mut foot = row![text(status).size(12).color(ink).width(Length::Fill)].spacing(12).align_y(Alignment::Center);
    if strategy {
        foot = foot.push(
            button(container(text(msg("toolbar.backtest", "Backtest")).size(12)).center_y(Length::Fill))
                .height(26)
                .padding([0, 9])
                .style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 6.0))
                .on_press(send(ScriptMsg::Backtest)),
        );
    }
    let foot = container(foot)
        .width(Length::Fill)
        .height(if strategy { 34.0 } else { 29.0 })
        .align_y(Alignment::Center)
        .padding(Padding { left: 14.0, right: 8.0, ..Padding::ZERO })
        .style(fill(p.over(p.surface)));

    let body = column![head, rule(p), code, rule(p), foot].width(Length::Fill);
    let edge = container(Space::new().width(1).height(Length::Fill)).style(fill(p.border));
    row![edge, body].width(width).height(Length::Fill).into()
}

/// The gutter and the text, `width` wide. The caller's scrollable moves them together.
fn code_view<'a>(edited: &'a Editor, width: f32, error_line: Option<usize>, p: ChartPalette) -> Element<'a, Message> {
    let count = edited.content.line_count();
    let active = edited.line();
    let gutter = 12.0 + count.to_string().len() as f32 * CHAR + 10.0;
    let mut numbers = Column::new();
    for n in 0..count {
        let ink = if n == active { p.bright } else { p.text_muted };
        numbers = numbers.push(
            container(text((n + 1).to_string()).size(SIZE).line_height(text::LineHeight::Absolute(LINE.into())).font(MONO).color(ink))
                .height(LINE)
                .align_right(gutter - 10.0),
        );
    }
    // Past the folding column the reference keeps, and the text's own inset.
    let left = 19.5;
    let longest = edited.content.lines().map(|l| l.text.chars().count()).max().unwrap_or(0) as f32;
    let wide = (width - gutter - left + 10.0).max(longest * CHAR + 30.0);
    let mut tints = Column::new();
    for n in 0..count {
        let tint = if error_line == Some(n) {
            Some(p.bear.scale_alpha(0.16))
        } else if n == active {
            Some(p.accent.scale_alpha(0.07))
        } else {
            None
        };
        let line = container(Space::new()).width(wide).height(LINE);
        tints = tints.push(match tint {
            Some(c) => line.style(fill(c)),
            None => line,
        });
    }
    let inks = Inks([p.accent_text, p.up_text, p.down_text, p.text_muted, p.bright, p.text]);
    let editor: TextEditor<'a, _, Message> = iced::widget::text_editor(&edited.content)
        .on_action(|a| send(ScriptMsg::Editor(EditorMsg::Action(a))))
        .key_binding(|press| binding(press, &edited.content, &|e| send(ScriptMsg::Editor(e)), &send(ScriptMsg::Save), &send(ScriptMsg::Run)))
        .highlight_with::<Js>(inks, |c, _| Format { color: Some(*c), font: None::<Font> })
        .font(MONO)
        .size(SIZE)
        .line_height(text::LineHeight::Absolute(LINE.into()))
        .wrapping(Wrapping::None)
        .width(wide)
        // Its whole height: the page around it scrolls, not the editor.
        .height(count as f32 * LINE)
        .padding(Padding { left: 6.0, ..Padding::ZERO })
        .style(move |_, _| text_editor::Style {
            background: Color::TRANSPARENT.into(),
            border: iced::Border::default(),
            placeholder: p.text_muted,
            value: p.bright,
            selection: p.accent.scale_alpha(0.28),
        });
    let code = scrollable(stack![tints, editor])
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4)))
        .style(controls::scroll_style(p))
        .width(Length::Fill);
    column![row![numbers, Space::new().width(left), code]].padding(Padding { top: 4.0, bottom: 4.0, ..Padding::ZERO }).into()
}

/// A menu row: 36 px of room for the icon.
fn menu_row<'a>(icon: Option<&'static Shape>, label: String, on: bool, press: Message, p: ChartPalette) -> button::Button<'a, Message> {
    let lead: Element<'a, Message> = icon.map_or_else(|| Space::new().width(16).into(), |s| glyph(s, 16.0, p.text_muted));
    let ink = if on { p.bright } else { p.text };
    button(
        container(row![lead, text(label).size(13).wrapping(Wrapping::None).width(Length::Fill)].spacing(10).align_y(Alignment::Center))
            .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(30)
    .padding([0, 10])
    .style(controls::face(p, on.then_some(p.bright.scale_alpha(0.16)), ink, Color::TRANSPARENT, 4.0))
    .on_press(press)
}

fn title_menu<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let ui = &app.script_ui;
    let mut list = Column::new();
    for s in app.scripts.list() {
        let on = ui.current.as_deref() == Some(s.id.as_str());
        let name = if s.name.is_empty() { msg("script.untitled", "Untitled script").to_string() } else { s.name.clone() };
        let line = menu_row(None, name, on, send(ScriptMsg::Pick(s.id.clone())), p);
        // The star shows on a favourite and under the pointer.
        let star: Element<'a, Message> = if s.favorite || ui.hovered.as_deref() == Some(s.id.as_str()) {
            let (shape, ink) = if s.favorite { (&glyphs::STAR_FILLED, p.warning) } else { (&glyphs::STAR, p.text_muted) };
            button(container(glyph(shape, 14.0, ink)).center(Length::Fill))
                .width(24)
                .height(30)
                .padding(0)
                .style(controls::face(p, None, ink, Color::TRANSPARENT, 4.0))
                .on_press(send(ScriptMsg::Favorite(s.id.clone(), !s.favorite)))
                .into()
        } else {
            Space::new().width(24).into()
        };
        let line = stack![line, container(star).align_right(Length::Fill).padding(Padding { right: 4.0, ..Padding::ZERO })];
        list = list.push(mouse_area(line).on_enter(send(ScriptMsg::Hover(Some(s.id.clone())))).on_exit(send(ScriptMsg::Hover(None))));
    }
    let gap = || container(rule(p)).padding([4, 6]);
    let id = ui.current.clone().unwrap_or_default();
    let rows = app.scripts.list().len() as f32 + 4.0;
    list = list
        .push(gap())
        .push(menu_row(Some(&glyphs::PLUS), msg("script.new_indicator", "New indicator").into(), false, send(ScriptMsg::New { strategy: false }), p))
        .push(menu_row(Some(&glyphs::PLUS), msg("script.new_strategy", "New strategy").into(), false, send(ScriptMsg::New { strategy: true }), p))
        .push(gap())
        .push(menu_row(None, msg("script.rename", "Rename…").into(), false, send(ScriptMsg::AskRename), p))
        .push(menu_row(None, msg("script.delete", "Delete…").into(), false, send(ScriptMsg::AskDelete(id)), p));
    // Rows, the two separators and the padding.
    let tall = 30.0 * rows + 18.0 + 14.0;
    let menu = iced::widget::opaque(
        container(scrollable(list).direction(controls::scrollbar()).style(controls::scroll_style(p)))
            .width(240)
            .height(tall.min(app.window_size(&app.focus).height - 120.0))
            .padding(7)
            .style(controls::popup(p, p.strong, 6.0)),
    );
    // It hangs 8 under the name and 2 to its right.
    container(menu).padding(Padding { top: 4.0, left: 2.0, ..Padding::ZERO }).into()
}

/// The question in front: a new name, or whether to delete.
pub fn dialog<'a>(app: &'a App, window: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
    let question = app.script_ui.question.as_ref()?;
    let answer = |label: &'static str, m: ScriptMsg| controls::outline_button(label, Some(send(m)), p);
    let (title, body, yes): (&str, Element<'a, Message>, &str) = match question {
        Question::Rename(_, typed) => (
            msg("script.rename_title", "Rename script"),
            controls::field(msg("script.name", "Script name"), typed, |s| send(ScriptMsg::Name(s)), p)
                .id("script-name")
                .on_submit(send(ScriptMsg::Confirm))
                .into(),
            msg("script.rename_ok", "Rename"),
        ),
        Question::Delete(id) => {
            let name = app.scripts.get(id).map_or("", |s| s.name.as_str());
            let ask = msg("script.delete_ask", "Delete “{name}”? This cannot be undone. Charts that show it keep it until you remove it.").replace("{name}", name);
            (msg("script.delete_title", "Delete script"), text(ask).size(13).color(p.text).into(), msg("script.delete_ok", "Delete"))
        }
    };
    let footer = row![Space::new().width(Length::Fill), answer(msg("dialog.cancel", "Cancel"), ScriptMsg::Deny), answer(yes, ScriptMsg::Confirm)].spacing(8);
    let size: Size = app.window_size(window);
    let at = Point::new((size.width - 420.0).max(0.0) / 2.0, size.height * 0.25);
    let body = column![body, footer].spacing(16).padding(16);
    Some(controls::dialog(title.to_string(), "", body, (420.0, None), at, send(ScriptMsg::Deny), Message::DialogGrab, p))
}

/// The Indicators dialog's "My scripts" list: the saved scripts and the indicators of this computer.
pub fn library<'a>(app: &'a App, query: &str, p: ChartPalette) -> Element<'a, Message> {
    let all = app.scripts.list();
    let local: Vec<_> = study_app::descriptors().iter().filter(|d| study_app::is_local(d.type_id)).collect();
    if all.is_empty() && local.is_empty() {
        return container(
            column![
                text(msg("script.none_title", "No personal scripts yet")).size(14).font(semibold()).color(p.bright),
                text(msg("script.none_text", "Write your own indicators and strategies in JavaScript, then add them to the chart from here."))
                    .size(13)
                    .color(p.text_muted)
                    .center(),
                controls::outline_button(msg("script.create", "Create script"), Some(send(ScriptMsg::Open(None))), p),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .center_x(Length::Fill)
        .padding([60, 40])
        .into();
    }
    let untitled = |s: &str| if s.is_empty() { msg("script.untitled", "Untitled script").to_string() } else { s.to_string() };
    let starred = app.favorite_indicators();
    let row = |id: String, name: String, tag, star: bool, on_star, actions, press| {
        let key = id.clone();
        let picture = crate::icons::pictures::indicator(&id, !app.is_dark);
        controls::picker_card(name, picture, tag, star, app.picker_hover.as_deref() == Some(&id), on_star, actions, press, move |over| Message::PickerHover(key.clone(), over), p)
    };
    let mut rows: Vec<(bool, String, Element<'a, Message>)> = Vec::new();
    for s in all.into_iter().filter(|s| query.is_empty() || s.name.to_lowercase().contains(query)) {
        let id = s.id.clone();
        let actions = vec![
            (&glyphs::SCRIPT, msg("script.open", "Open in editor"), send(ScriptMsg::Open(Some(id.clone())))),
            (&glyphs::TRASH, msg("script.remove", "Delete"), send(ScriptMsg::AskDelete(id.clone()))),
        ];
        let tag = is_strategy(&s.source).then(|| msg("script.badge", "strategy"));
        let line = row(format!("script:{id}"), untitled(&s.name), tag, s.favorite, send(ScriptMsg::Favorite(id.clone(), !s.favorite)), actions, send(ScriptMsg::Add(id)));
        rows.push((!s.favorite, s.name.to_lowercase(), line));
    }
    for d in local {
        let (id, name) = (d.type_id.to_string(), study_app::title(d.type_id));
        if !query.is_empty() && ![name, d.title, d.type_id].iter().any(|n| n.to_lowercase().contains(query)) {
            continue;
        }
        let star = starred.contains(&id);
        let line = row(id.clone(), name.into(), None, star, Message::FavoriteIndicator(id.clone()), Vec::new(), Message::AddIndicator(id));
        rows.push((!star, name.to_lowercase(), line));
    }
    if rows.is_empty() {
        return container(text(msg("indicators.none", "No indicators match.")).size(13).color(p.text_muted)).center_x(Length::Fill).padding(12).into();
    }
    rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    controls::cards(rows.into_iter().map(|r| r.2))
}
