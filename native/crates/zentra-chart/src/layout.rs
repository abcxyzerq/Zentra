use iced::Size;
use zentra_core::{PaneBounds, PaneLayout, PriceScalePosition};

pub const PRICE_AXIS_WIDTH: f32 = 64.0;
pub const TIME_AXIS_HEIGHT: f32 = 22.0;
/// How far from the line between two panes the pointer still takes it.
pub const DIVIDER_REACH: f32 = 4.0;

/// Hit-test region inside the chart canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitZone {
    Plot { pane_index: usize },
    PriceAxis { pane_index: usize },
    TimeAxis,
    Divider { index: usize },
}

/// The physical pixels under a canvas. Edges that fall between two of them come out blurred.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelGrid {
    scale: f32,
    origin: (f32, f32),
}

impl Default for PixelGrid {
    fn default() -> Self {
        Self { scale: 1.0, origin: (0.0, 0.0) }
    }
}

impl PixelGrid {
    /// For a canvas whose corner is at `origin` in a window of `scale` physical per logical pixel.
    pub fn new(scale: f32, origin: (f32, f32)) -> Self {
        Self { scale: if scale.is_finite() && scale > 0.0 { scale } else { 1.0 }, origin }
    }

    fn edge(self, v: f32, origin: f32) -> f32 {
        ((v + origin) * self.scale).round() / self.scale - origin
    }

    /// The nearest edge between two pixel columns, and between two rows.
    pub fn x(self, v: f32) -> f32 {
        self.edge(v, self.origin.0)
    }

    pub fn y(self, v: f32) -> f32 {
        self.edge(v, self.origin.1)
    }

    /// The width of a hairline: whole pixels, one at least.
    pub fn line(self) -> f32 {
        self.scale.round().max(1.0) / self.scale
    }

    /// The middle of a hairline at `v`.
    pub fn line_x(self, v: f32) -> f32 {
        self.x(v - self.line() / 2.0) + self.line() / 2.0
    }

    pub fn line_y(self, v: f32) -> f32 {
        self.y(v - self.line() / 2.0) + self.line() / 2.0
    }

    /// Left edge and width of a bar around `center`, with a hairline exactly in its middle.
    pub fn bar(self, center: f32, width: f32) -> (f32, f32) {
        let hair = (self.line() * self.scale).round();
        let side = ((width * self.scale - hair) / 2.0).round().max(0.0);
        let left = self.line_x(center) - self.line() / 2.0 - side / self.scale;
        (left, (2.0 * side + hair) / self.scale)
    }
}

/// Precomputed pixel layout for the plot area, axes, and multi-pane slices.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartGeometry {
    pub width: f32,
    pub height: f32,
    pub plot_x: f32,
    pub plot_width: f32,
    pub plot_height: f32,
    pub price_axis_x: f32,
    pub price_axis_width: f32,
    pub time_axis_y: f32,
    pub time_axis_height: f32,
    pub panes: Vec<PaneBounds>,
    pub pixels: PixelGrid,
}

impl ChartGeometry {
    /// Computes chart layout geometry for a canvas of `size`.
    pub fn compute(size: Size, panes: &PaneLayout, position: PriceScalePosition) -> Self {
        let width = size.width.max(1.0);
        let height = size.height.max(1.0);

        let price_axis_width = PRICE_AXIS_WIDTH.min(width * 0.4).max(1.0);
        let time_axis_height = TIME_AXIS_HEIGHT.min(height * 0.35).max(1.0);

        let plot_width = (width - price_axis_width).max(1.0);
        let plot_height = (height - time_axis_height).max(1.0);

        let (plot_x, price_axis_x) = match position {
            PriceScalePosition::Right => (0.0, plot_width),
            PriceScalePosition::Left => (price_axis_width, 0.0),
        };

        let pane_bounds = panes.compute_bounds(plot_height);

        Self {
            width,
            height,
            plot_x,
            plot_width,
            plot_height,
            price_axis_x,
            price_axis_width,
            time_axis_y: plot_height,
            time_axis_height,
            panes: pane_bounds,
            pixels: PixelGrid::default(),
        }
    }

    /// Returns the hit-test zone containing `(x, y)`, if inside the chart bounds.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitZone> {
        if x < 0.0 || y < 0.0 || x > self.width || y > self.height {
            return None;
        }
        for i in 0..self.panes.len().saturating_sub(1) {
            let p = &self.panes[i];
            // Behind a maximized pane.
            if p.top + p.height < 0.0 || self.panes[i + 1].top < 0.0 {
                continue;
            }
            if y <= self.time_axis_y && (y - self.panes[i + 1].top).abs() <= DIVIDER_REACH {
                return Some(HitZone::Divider { index: i });
            }
        }
        if y >= self.time_axis_y {
            return Some(HitZone::TimeAxis);
        }

        // Find matching pane slice.
        let pane_index = self
            .panes
            .iter()
            .position(|p| y >= p.top && y <= p.top + p.height)
            .unwrap_or(0);

        if x >= self.price_axis_x && x <= self.price_axis_x + self.price_axis_width {
            Some(HitZone::PriceAxis { pane_index })
        } else {
            Some(HitZone::Plot { pane_index })
        }
    }

    /// Returns the pane bounds for a given pane index.
    pub fn pane(&self, index: usize) -> Option<&PaneBounds> {
        self.panes.get(index)
    }

    /// The panes on screen: all, or only the maximized one.
    pub fn shown(&self) -> impl Iterator<Item = &PaneBounds> {
        self.panes.iter().filter(|p| p.top >= 0.0)
    }

    /// Returns the bounds of the pane `pane_id` while it is on screen.
    pub fn pane_by_id(&self, pane_id: &str) -> Option<&PaneBounds> {
        self.shown().find(|p| p.id == pane_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_hairlines_fill_whole_pixels() {
        for (scale, origin) in [(1.0, 0.0), (1.25, 37.0), (1.5, 45.3), (2.0, 10.25)] {
            let px = PixelGrid::new(scale, (origin, origin));
            let whole = |v: f32| ((v + origin) * scale - ((v + origin) * scale).round()).abs() < 1e-2;
            for v in [3.3, 100.49, 251.75] {
                assert!(whole(px.x(v)) && whole(px.line_x(v) - px.line() / 2.0) && whole(px.line_y(v) + px.line() / 2.0));
                let (left, width) = px.bar(v, 7.4);
                assert!(whole(left) && whole(left + width), "{scale} {v}");
                // The wick has as many pixels of the body on its left as on its right.
                assert!(whole(left + (width - px.line()) / 2.0), "{scale} {v}");
                assert!((left + width / 2.0 - v).abs() * scale <= 0.51);
            }
        }
    }

    #[test]
    fn hit_tests_plot_axes_and_divider() {
        let mut panes = PaneLayout::new();
        panes.add_pane("rsi_1", 0.35);

        let geom = ChartGeometry::compute(
            Size::new(800.0, 500.0),
            &panes,
            PriceScalePosition::Right,
        );
        assert_eq!(geom.panes.len(), 2);
        assert_eq!(geom.plot_width, 800.0 - PRICE_AXIS_WIDTH);
        assert_eq!(geom.plot_height, 500.0 - TIME_AXIS_HEIGHT);

        // Main plot area
        assert_eq!(geom.hit_test(100.0, 50.0), Some(HitZone::Plot { pane_index: 0 }));

        // Price axis on the right
        assert_eq!(
            geom.hit_test(760.0, 50.0),
            Some(HitZone::PriceAxis { pane_index: 0 })
        );

        // Time axis at bottom
        assert_eq!(geom.hit_test(100.0, 490.0), Some(HitZone::TimeAxis));

        // Divider between pane 0 and pane 1
        let div_y = geom.panes[0].top + geom.panes[0].height - 3.0;
        assert_eq!(geom.hit_test(100.0, div_y), Some(HitZone::Divider { index: 0 }));

        // Second pane plot area
        let p1_y = geom.panes[1].top + geom.panes[1].height * 0.5;
        assert_eq!(geom.hit_test(100.0, p1_y), Some(HitZone::Plot { pane_index: 1 }));
    }

    #[test]
    fn left_price_axis_shifts_plot_x() {
        let panes = PaneLayout::new();
        let geom = ChartGeometry::compute(
            Size::new(600.0, 400.0),
            &panes,
            PriceScalePosition::Left,
        );
        assert_eq!(geom.price_axis_x, 0.0);
        assert_eq!(geom.plot_x, PRICE_AXIS_WIDTH);
        assert_eq!(
            geom.hit_test(20.0, 100.0),
            Some(HitZone::PriceAxis { pane_index: 0 })
        );
        assert_eq!(geom.hit_test(200.0, 100.0), Some(HitZone::Plot { pane_index: 0 }));
    }
}
