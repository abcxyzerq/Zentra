//! What the dialog, the toolbar and the templates change in a drawing's style.

use super::*;
use DrawingMsg as M;

/// `style` with the field saved as `key` set, or unset for null.
pub fn with_field(style: &DrawingStyle, key: &str, value: &serde_json::Value) -> DrawingStyle {
    let mut v = serde_json::to_value(style).unwrap_or_default();
    match v.as_object_mut() {
        Some(o) if value.is_null() => {
            o.remove(key);
        }
        Some(o) => {
            o.insert(key.into(), value.clone());
        }
        None => {}
    }
    serde_json::from_value(v).unwrap_or_else(|_| style.clone())
}

/// A control's change: most keys are a style field, a few stand for two.
/// `set_style` as the tool `tool_id` takes it: where every line has its level's colour, the line
/// colour paints them all.
pub fn set_tool_style(tool_id: &str, s: &mut DrawingStyle, key: &str, value: &serde_json::Value) {
    set_style(s, key, value);
    if key == "color"
        && matches!(tool_id, "fib-ratio-fan" | "fib-time-zones" | "fib-channel" | "fib-trend-time" | "gann-fan")
        && let Some(color) = value.as_str()
    {
        let mut levels = s.levels.clone().or_else(|| zentra_drawings::tools::default_levels(tool_id)).unwrap_or_default();
        for level in &mut levels {
            level.color = Some(color.to_string());
        }
        s.levels = Some(levels);
    }
}

pub fn set_style(s: &mut DrawingStyle, key: &str, value: &serde_json::Value) {
    match (key, value.as_str()) {
        ("extend", _) => {
            let n = value.as_u64().unwrap_or(0);
            s.extend_left = Some(n & 1 != 0);
            s.extend_right = Some(n & 2 != 0);
        }
        ("fibSet", Some(name)) => {
            let (levels, reverse) = zentra_drawings::tools::retracement_set(name);
            s.levels = Some(levels);
            *s = with_field(s, "reverse", &serde_json::json!(reverse));
        }
        // Each side of a zone keeps its own opacity; a plain colour is a full one.
        ("profitColor" | "stopColor", Some(c)) if c.len() == 7 => *s = with_field(s, key, &serde_json::json!(format!("{c}ff"))),
        // A fill's opacity is kept beside its colour.
        ("fillColor", Some(c)) if c.len() == 9 && c.is_ascii() => {
            *s = with_field(s, key, &serde_json::json!(&c[..7]));
            s.fill_opacity = u8::from_str_radix(&c[7..], 16).ok().map(|a| f64::from(a) / 255.0);
        }
        ("fillColor", Some(_)) => {
            *s = with_field(s, key, value);
            s.fill_opacity = Some(1.0);
        }
        _ => *s = with_field(s, key, value),
    }
}

impl App {
    /// A template's style over the built-in one; the typed text stays.
    pub(crate) fn templated(&self, d: &Drawing, style: &DrawingStyle) -> DrawingStyle {
        let mut out = zentra_drawings::default_style(&d.tool).merged(style);
        out.text = d.style.text.clone();
        out.show_on = d.style.show_on.clone();
        out
    }

    pub(crate) fn level_colour(&mut self, i: usize, colour: Option<&str>) {
        let manager = &mut self.view_state.drawings.manager;
        let Some(id) = manager.selected_id().map(str::to_string) else { return };
        manager.edit(&id, |d| {
            let mut levels = rows::levels_of(d);
            if let Some(level) = levels.get_mut(i) {
                level.color = colour.map(str::to_string);
                d.style.levels = Some(levels);
            }
        });
    }

    pub(crate) fn typed_number(&mut self, key: &str, v: f64) {
        let manager = &mut self.view_state.drawings.manager;
        let Some(d) = manager.selected() else { return };
        let (id, long, is_position) = (d.id.clone(), d.tool == "position", matches!(d.tool.as_str(), "position" | "shortposition"));
        let tick = if self.engine.symbol.tick_size > 0.0 { self.engine.symbol.tick_size } else { 0.01 };
        let snap = |p: f64| (p / tick).round() * tick;
        let side = if long { 1.0 } else { -1.0 };
        self.view_state.drawings.manager.edit(&id, |d| {
            if let Some(i) = key.strip_prefix('p').and_then(|i| i.parse::<usize>().ok()) {
                if let Some(a) = d.anchors.get_mut(i) {
                    a.price = v;
                }
                return;
            }
            if let Some(i) = key.strip_prefix('l').and_then(|i| i.parse::<usize>().ok()) {
                let mut levels = rows::levels_of(d);
                if let Some(level) = levels.get_mut(i) {
                    level.value = v;
                    d.style.levels = Some(levels);
                }
                return;
            }
            match key {
                // Too small or too large while still typing: the line waits.
                "markerWidth" if (4.0..=60.0).contains(&v) => d.style.line_width = Some(v.round()),
                "accountSize" if v > 0.0 => d.style.account_size = Some(v),
                "riskPercent" if v > 0.0 => d.style.risk_percent = Some(v),
                "lotSize" if v > 0.0 => set_style(&mut d.style, key, &serde_json::json!(v)),
                "vpRows" if v >= 1.0 => d.style.vp_rows = Some(v.min(500.0) as u32),
                "waves" if v >= 1.0 => d.style.levels = Some(zentra_drawings::tools::sonic_circles(v.min(24.0) as u32)),
                "maxCurvature" if v >= 1.0 => d.style.choice = Some((v.min(64.0) as u32).to_string()),
                "mach" if v >= 1.0 => d.style.mach = Some(v),
                "widthPct" | "valueAreaPct" if (0.0..=100.0).contains(&v) => set_style(&mut d.style, key, &serde_json::json!(v)),
                "multiplier" if v > 0.0 => set_style(&mut d.style, key, &serde_json::json!(v)),
                _ => {}
            }
            if !is_position || d.anchors.len() < 3 {
                return;
            }
            let entry = d.anchors[0].price;
            match key {
                "entry" => d.anchors[0].price = snap(v),
                "stop" => d.anchors[1].price = snap(v),
                "target" => d.anchors[2].price = snap(v),
                "stopTicks" => d.anchors[1].price = entry - side * v.abs().max(1.0) * tick,
                "targetTicks" => d.anchors[2].price = entry + side * v.abs().max(1.0) * tick,
                _ => return,
            }
            // Target and stop keep at least one tick from the entry, on their own sides.
            let entry = d.anchors[0].price * side;
            d.anchors[1].price = side * (d.anchors[1].price * side).min(entry - tick);
            d.anchors[2].price = side * (d.anchors[2].price * side).max(entry + tick);
        });
    }

    pub(crate) fn update_templates(&mut self, msg: M) {
        match msg {
            M::Preview(style) => {
                self.unpreview();
                if let Some(style) = style
                    && let Some(d) = self.selected()
                {
                    let (id, old) = (d.id.clone(), d.style.clone());
                    let shown = self.templated(d, &style);
                    self.view_state.drawings.manager.peek(&id, |d| d.style = shown);
                    self.drawing_ui.preview = Some((id, old));
                }
            }
            M::ApplyStyle(style) => {
                self.unpreview();
                if let Some(d) = self.selected() {
                    let (id, next) = (d.id.clone(), self.templated(d, &style));
                    self.view_state.drawings.manager.edit(&id, |d| d.style = next);
                }
                self.drawing_ui.popover = None;
            }
            M::TemplateAsk => {
                self.drawing_ui.popover = None;
                if let Some(d) = self.selected() {
                    self.drawing_ui.template_name = Some(TemplateName { id: d.id.clone(), name: String::new(), replace: false });
                }
            }
            M::TemplateNamed(name) => {
                if let Some(t) = &mut self.drawing_ui.template_name {
                    t.name = name;
                    t.replace = false;
                }
            }
            M::TemplateSubmit | M::TemplateAnswer(true) => {
                let Some(t) = &mut self.drawing_ui.template_name else { return };
                let Some(cell) = self.cells.get_mut(&self.active) else { return };
                let manager = &mut cell.view_state.drawings.manager;
                let name = t.name.trim().to_string();
                if name.is_empty() {
                    return;
                }
                let exists = manager.get(&t.id).is_some_and(|d| manager.settings.named.get(&d.tool).is_some_and(|l| l.contains_key(&name)));
                if exists && matches!(msg, M::TemplateSubmit) {
                    t.replace = true;
                    return;
                }
                manager.save_template(&t.id, &name);
                self.drawing_ui.template_name = None;
            }
            M::TemplateAnswer(false) => {
                if let Some(t) = &mut self.drawing_ui.template_name {
                    t.replace = false;
                }
            }
            M::TemplateDelete(name) => {
                self.unpreview();
                if let Some(tool_id) = self.selected().map(|d| d.tool.clone()) {
                    self.view_state.drawings.manager.delete_template(&tool_id, &name);
                }
            }
            M::TemplateCancel => self.drawing_ui.template_name = None,
            _ => {}
        }
    }
}
