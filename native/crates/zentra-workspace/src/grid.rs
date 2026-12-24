//! The chart grids: cell rectangles, splitters and resizable tracks.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutId {
    #[default]
    One,
    TwoH,
    TwoV,
    ThreeL,
    FourL,
    ThreeR,
    ThreeT,
    FourT,
    ThreeB,
    Four,
    Eight,
    /// Columns by rows, for the shapes without a name of their own. Made by `LayoutId::grid`.
    Grid(u8, u8),
}

/// The most columns and rows a grid can have.
pub const MAX_TRACKS: usize = 4;

/// A cell's place in the grid: first column and row, and how many it spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub col: usize,
    pub col_span: usize,
    pub row: usize,
    pub row_span: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Columns,
    Rows,
}

/// A draggable line between two tracks; `index` is the track before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Splitter {
    pub axis: Axis,
    pub index: usize,
    pub rect: Rect,
}

const fn c(col: usize, row: usize, col_span: usize, row_span: usize) -> Cell {
    Cell { col, col_span, row, row_span }
}

impl LayoutId {
    /// The layouts with a name.
    pub const NAMED: [LayoutId; 11] = [
        Self::One, Self::TwoH, Self::TwoV, Self::ThreeL, Self::ThreeR, Self::ThreeT,
        Self::ThreeB, Self::Four, Self::FourL, Self::FourT, Self::Eight,
    ];

    /// The even grid of `cols` by `rows`, each from 1 to `MAX_TRACKS`.
    pub fn grid(cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.clamp(1, MAX_TRACKS), rows.clamp(1, MAX_TRACKS));
        match (cols, rows) {
            (1, 1) => Self::One,
            (2, 1) => Self::TwoH,
            (1, 2) => Self::TwoV,
            (2, 2) => Self::Four,
            (4, 2) => Self::Eight,
            _ => Self::Grid(cols as u8, rows as u8),
        }
    }

    /// Columns and rows of an even grid; `None` for a layout with one big chart.
    pub fn even(self) -> Option<(usize, usize)> {
        let (cols, rows) = self.tracks();
        (cols * rows == self.len()).then_some((cols, rows))
    }

    /// The id that saved documents hold; a grid's is `g<rows>x<columns>`.
    pub fn id(self) -> String {
        match self {
            Self::One => "1",
            Self::TwoH => "2h",
            Self::TwoV => "2v",
            Self::ThreeL => "3-left",
            Self::FourL => "4-left",
            Self::ThreeR => "3-right",
            Self::ThreeT => "3-top",
            Self::FourT => "4-top",
            Self::ThreeB => "3-bottom",
            Self::Four => "4",
            Self::Eight => "8",
            Self::Grid(cols, rows) => return format!("g{rows}x{cols}"),
        }
        .into()
    }

    pub fn from_id(id: &str) -> Option<Self> {
        if let Some((rows, cols)) = id.strip_prefix('g').and_then(|g| g.split_once('x')) {
            let track = |t: &str| t.parse::<usize>().ok().filter(|n| (1..=MAX_TRACKS).contains(n));
            return Some(Self::grid(track(cols)?, track(rows)?));
        }
        // Documents of the first native builds.
        match id {
            "3l" => return Some(Self::ThreeL),
            "3r" => return Some(Self::ThreeR),
            "3t" => return Some(Self::ThreeT),
            "3b" => return Some(Self::ThreeB),
            "6" => return Some(Self::grid(3, 2)),
            _ => {}
        }
        Self::NAMED.into_iter().find(|l| l.id() == id)
    }

    /// (columns, rows)
    pub fn tracks(self) -> (usize, usize) {
        match self {
            Self::One => (1, 1),
            Self::TwoH => (2, 1),
            Self::TwoV => (1, 2),
            Self::ThreeL | Self::ThreeR | Self::ThreeT | Self::ThreeB | Self::Four => (2, 2),
            Self::FourL => (2, 3),
            Self::FourT => (3, 2),
            Self::Eight => (4, 2),
            Self::Grid(cols, rows) => (cols.into(), rows.into()),
        }
    }

    pub fn cells(self) -> Vec<Cell> {
        match self {
            Self::ThreeL => vec![c(0, 0, 1, 2), c(1, 0, 1, 1), c(1, 1, 1, 1)],
            Self::FourL => vec![c(0, 0, 1, 3), c(1, 0, 1, 1), c(1, 1, 1, 1), c(1, 2, 1, 1)],
            Self::ThreeR => vec![c(1, 0, 1, 2), c(0, 0, 1, 1), c(0, 1, 1, 1)],
            Self::ThreeT => vec![c(0, 0, 2, 1), c(0, 1, 1, 1), c(1, 1, 1, 1)],
            Self::FourT => vec![c(0, 0, 3, 1), c(0, 1, 1, 1), c(1, 1, 1, 1), c(2, 1, 1, 1)],
            Self::ThreeB => vec![c(0, 1, 2, 1), c(0, 0, 1, 1), c(1, 0, 1, 1)],
            _ => {
                let (cols, rows) = self.tracks();
                (0..rows).flat_map(|r| (0..cols).map(move |col| c(col, r, 1, 1))).collect()
            }
        }
    }

    pub fn len(self) -> usize {
        self.cells().len()
    }

    pub fn is_empty(self) -> bool {
        false
    }
}

/// Relative track sizes; each list sums to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Tracks {
    pub cols: Vec<f32>,
    pub rows: Vec<f32>,
}

/// The smallest share of the grid a track can be dragged to.
pub const MIN_TRACK: f32 = 0.1;

impl Tracks {
    pub fn even(layout: LayoutId) -> Self {
        let (c, r) = layout.tracks();
        Self { cols: vec![1.0 / c as f32; c], rows: vec![1.0 / r as f32; r] }
    }

    /// `sizes` as saved, or `None` when they do not fit the layout.
    pub fn checked(layout: LayoutId, cols: Vec<f32>, rows: Vec<f32>) -> Option<Self> {
        let (c, r) = layout.tracks();
        let ok = |v: &[f32], n: usize| {
            v.len() == n && v.iter().all(|x| x.is_finite() && *x > 0.0) && (v.iter().sum::<f32>() - 1.0).abs() < 0.01
        };
        (ok(&cols, c) && ok(&rows, r)).then_some(Self { cols, rows })
    }

    /// Moves the line after track `index` by `delta` pixels of a grid `size` pixels long.
    pub fn resize(&mut self, axis: Axis, index: usize, delta: f32, size: f32) -> bool {
        let v = match axis {
            Axis::Columns => &mut self.cols,
            Axis::Rows => &mut self.rows,
        };
        if index + 1 >= v.len() || size <= 0.0 || !delta.is_finite() {
            return false;
        }
        let pair = v[index] + v[index + 1];
        if pair < 2.0 * MIN_TRACK {
            return false;
        }
        let a = (v[index] + delta / size).clamp(MIN_TRACK, pair - MIN_TRACK);
        let changed = a != v[index];
        v[index] = a;
        v[index + 1] = pair - a;
        changed
    }

    fn spans(sizes: &[f32], total: f32, gap: f32) -> Vec<(f32, f32)> {
        let free = (total - gap * (sizes.len() - 1) as f32).max(0.0);
        let mut at = 0.0;
        sizes
            .iter()
            .map(|s| {
                let span = (at, s * free);
                at += s * free + gap;
                span
            })
            .collect()
    }

    /// The rectangle of each cell of `layout` in an area of `w` by `h`.
    pub fn rects(&self, layout: LayoutId, w: f32, h: f32, gap: f32) -> Vec<Rect> {
        let cols = Self::spans(&self.cols, w, gap);
        let rows = Self::spans(&self.rows, h, gap);
        layout
            .cells()
            .iter()
            .map(|c| {
                let (x, y) = (cols[c.col].0, rows[c.row].0);
                let last_col = cols[c.col + c.col_span - 1];
                let last_row = rows[c.row + c.row_span - 1];
                Rect { x, y, w: last_col.0 + last_col.1 - x, h: last_row.0 + last_row.1 - y }
            })
            .collect()
    }

    /// Back to equal tracks along `axis`.
    pub fn reset(&mut self, axis: Axis) {
        let v = match axis {
            Axis::Columns => &mut self.cols,
            Axis::Rows => &mut self.rows,
        };
        let even = 1.0 / v.len() as f32;
        v.fill(even);
    }

    /// The gaps between charts, `gap` thick. One line runs through every crossing it can: only a
    /// chart that spans the boundary breaks it.
    pub fn splitters(&self, layout: LayoutId, w: f32, h: f32, gap: f32) -> Vec<Splitter> {
        let cells = layout.cells();
        let at = |col: usize, row: usize| {
            cells.iter().position(|c| (c.col..c.col + c.col_span).contains(&col) && (c.row..c.row + c.row_span).contains(&row))
        };
        let (cols, rows) = (Self::spans(&self.cols, w, gap), Self::spans(&self.rows, h, gap));
        let mut out = Vec::new();
        for (axis, lines, along) in [(Axis::Columns, &cols, &rows), (Axis::Rows, &rows, &cols)] {
            for index in 0..lines.len() - 1 {
                let seam = |k: usize| match axis {
                    Axis::Columns => at(index, k) != at(index + 1, k),
                    Axis::Rows => at(k, index) != at(k, index + 1),
                };
                let across = lines[index].0 + lines[index].1;
                let mut k = 0;
                while k < along.len() {
                    let from = k;
                    while k < along.len() && seam(k) {
                        k += 1;
                    }
                    if k > from {
                        let start = along[from].0;
                        let length = along[k - 1].0 + along[k - 1].1 - start;
                        let rect = match axis {
                            Axis::Columns => Rect { x: across, y: start, w: gap, h: length },
                            Axis::Rows => Rect { x: start, y: across, w: length, h: gap },
                        };
                        out.push(Splitter { axis, index, rect });
                    }
                    k += 1;
                }
            }
        }
        out
    }
}
