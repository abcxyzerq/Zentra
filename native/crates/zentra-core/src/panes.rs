use serde::{Deserialize, Serialize};

/// Relative layout specification for a single chart pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneSpec {
    pub id: String,
    pub stretch: f32,
    /// Shown as a strip with its legend only.
    #[serde(default)]
    pub collapsed: bool,
}

/// A divider is not dragged closer than this to the far edge of a pane.
const LEAST: f32 = 24.0;
/// Height of a collapsed pane.
pub const STRIP: f32 = 26.0;
/// Where panes behind a maximized one go: far above the chart, so nothing of them is drawn or hit.
const AWAY: f32 = -20_000.0;

/// Computed pixel rectangle (vertical slice) for a chart pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneBounds {
    pub id: String,
    pub top: f32,
    pub height: f32,
}

/// Multi-pane vertical layout manager. Always contains a `"main"` pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneLayout {
    panes: Vec<PaneSpec>,
    /// The pane that fills the chart.
    #[serde(default)]
    maximized: Option<String>,
}

impl Default for PaneLayout {
    fn default() -> Self {
        Self {
            panes: vec![PaneSpec {
                id: "main".to_string(),
                stretch: 1.0,
                collapsed: false,
            }],
            maximized: None,
        }
    }
}

impl PaneLayout {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn panes(&self) -> &[PaneSpec] {
        &self.panes
    }

    pub fn has_pane(&self, id: &str) -> bool {
        self.panes.iter().any(|p| p.id == id)
    }

    /// Adds a new sub-pane if `id` is not already present.
    pub fn add_pane(&mut self, id: impl Into<String>, stretch: f32) {
        let id = id.into();
        if self.has_pane(&id) {
            return;
        }
        self.panes.push(PaneSpec {
            id,
            stretch: stretch.max(0.05),
            collapsed: false,
        });
        self.maximized = None;
    }

    /// Removes a sub-pane by id. Refuses to remove `"main"`.
    pub fn remove_pane(&mut self, id: &str) -> bool {
        if id == "main" {
            return false;
        }
        let before = self.panes.len();
        self.panes.retain(|p| p.id != id);
        self.maximized.take_if(|m| m == id);
        self.panes.len() != before
    }

    pub fn maximized(&self) -> Option<&str> {
        self.maximized.as_deref()
    }

    /// Lets `id` fill the chart, or brings the other panes back.
    pub fn toggle_maximize(&mut self, id: &str) {
        let restore = self.maximized.is_some() || self.panes.len() < 2 || !self.has_pane(id);
        self.maximized = (!restore).then(|| id.to_string());
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
            p.collapsed = false;
        }
    }

    pub fn is_collapsed(&self, id: &str) -> bool {
        self.panes.iter().any(|p| p.id == id && p.collapsed)
    }

    /// Folds a pane to its strip, or opens it again. The price pane stays open.
    pub fn toggle_collapse(&mut self, id: &str) {
        self.maximized = None;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == id && id != "main") {
            p.collapsed = !p.collapsed;
        }
    }

    /// Moves a pane one place up or down. `false` when it is there already.
    pub fn move_pane(&mut self, id: &str, up: bool) -> bool {
        let Some(at) = self.panes.iter().position(|p| p.id == id) else { return false };
        let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|&t| t < self.panes.len()) };
        to.inspect(|&to| self.panes.swap(at, to)).is_some()
    }

    /// Gives the panes on both sides of a divider the same height.
    pub fn even(&mut self, idx: usize) {
        if let Some([a, b]) = self.panes.get_mut(idx..idx + 2)
            && !a.collapsed
            && !b.collapsed
        {
            let half = (a.stretch + b.stretch) * 0.5;
            (a.stretch, b.stretch) = (half, half);
        }
    }

    /// Resizes the divider between pane `idx` and `idx + 1` by `delta_y` pixels.
    pub fn resize_divider(&mut self, idx: usize, delta_y: f32, total_height: f32) {
        if idx + 1 >= self.panes.len() || total_height <= 1.0 || !delta_y.is_finite() {
            return;
        }
        if self.maximized.is_some() || self.panes[idx].collapsed || self.panes[idx + 1].collapsed {
            return;
        }
        let strips = STRIP * self.panes.iter().filter(|p| p.collapsed).count() as f32;
        let total_height = (total_height - strips).max(1.0);
        let total_stretch: f32 = self.panes.iter().filter(|p| !p.collapsed).map(|p| p.stretch.max(0.01)).sum();
        let d_stretch = (delta_y / total_height) * total_stretch;

        let combined = self.panes[idx].stretch + self.panes[idx + 1].stretch;
        let least = (LEAST / total_height * total_stretch).min(combined * 0.5);
        let above = (self.panes[idx].stretch + d_stretch).clamp(least, combined - least);
        self.panes[idx].stretch = above;
        self.panes[idx + 1].stretch = combined - above;
    }

    /// The panes' shares of the height, to go back to while a divider is dragged.
    pub fn stretches(&self) -> Vec<f32> {
        self.panes.iter().map(|p| p.stretch).collect()
    }

    /// Takes back shares noted earlier; panes that came or went since keep what they have.
    pub fn set_stretches(&mut self, stretches: &[f32]) {
        if stretches.len() == self.panes.len() {
            self.panes.iter_mut().zip(stretches).for_each(|(p, s)| p.stretch = *s);
        }
    }

    /// Computes vertical pixel bounds for every pane stacked without a gap.
    pub fn compute_bounds(&self, total_height: f32) -> Vec<PaneBounds> {
        if let Some(full) = &self.maximized {
            let place = |p: &PaneSpec| if p.id == *full { (0.0, total_height.max(1.0)) } else { (AWAY, 1.0) };
            return self.panes.iter().map(|p| (p, place(p))).map(|(p, (top, height))| PaneBounds { id: p.id.clone(), top, height }).collect();
        }
        let count = self.panes.len();
        let strips = STRIP * self.panes.iter().filter(|p| p.collapsed).count() as f32;
        let available = (total_height - strips).max(1.0);
        let open = || self.panes.iter().filter(|p| !p.collapsed);
        let stretch = |p: &PaneSpec| p.stretch.max(0.01);
        let total_stretch: f32 = open().map(stretch).sum();
        let height = |p: &PaneSpec| if p.collapsed { STRIP } else { available * stretch(p) / total_stretch };

        let mut top = 0.0_f32;
        let mut bounds = Vec::with_capacity(count);
        for (i, pane) in self.panes.iter().enumerate() {
            let height = if i + 1 == count { (total_height - top).max(1.0) } else { height(pane) };
            bounds.push(PaneBounds { id: pane.id.clone(), top, height });
            top += height;
        }
        bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> PaneLayout {
        let mut p = PaneLayout::new();
        p.add_pane("a", 0.333);
        p.add_pane("b", 0.333);
        p
    }

    #[test]
    fn a_maximized_pane_fills_the_chart_and_hides_the_rest() {
        let mut p = three();
        let before = p.compute_bounds(800.0);
        p.toggle_maximize("a");
        let full = p.compute_bounds(800.0);
        assert_eq!((full[1].top, full[1].height), (0.0, 800.0));
        assert!(full[0].top + full[0].height < 0.0 && full[2].top + full[2].height < 0.0);
        p.toggle_maximize("a");
        assert_eq!(p.compute_bounds(800.0), before);
    }

    #[test]
    fn a_collapsed_pane_is_a_strip_and_the_rest_fills_the_chart() {
        let mut p = three();
        p.toggle_collapse("a");
        p.toggle_collapse("main");
        let b = p.compute_bounds(800.0);
        assert_eq!(b[1].height, STRIP);
        assert!((b.iter().map(|x| x.height).sum::<f32>() - 800.0).abs() < 0.01);
        assert!(b[0].height > 400.0, "the price pane does not fold");
        p.toggle_collapse("a");
        assert_eq!(p, three());
    }

    #[test]
    fn panes_change_places_and_split_evenly() {
        let mut p = three();
        assert!(p.move_pane("b", true) && p.move_pane("b", true) && !p.move_pane("b", true));
        assert_eq!(p.panes().iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["b", "main", "a"]);
        p.even(0);
        let b = p.compute_bounds(800.0);
        assert!((b[0].height - b[1].height).abs() < 0.01);
    }

    #[test]
    fn a_divider_stops_24_px_from_the_far_edge() {
        let mut p = three();
        p.resize_divider(0, 5000.0, 800.0);
        let b = p.compute_bounds(800.0);
        assert!((b[1].height - 24.0).abs() < 0.5, "{b:?}");
        assert!((b[2].top + b[2].height - 800.0).abs() < 0.01);
    }
}
