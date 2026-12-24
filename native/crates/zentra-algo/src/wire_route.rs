//! Wires on the Strategies canvas go around the cards: an orthogonal path found with A* on a coarse
//! grid, where a bend costs extra so a wire takes few of them.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub use crate::strategy_links::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// The side of its node a port sits on: its wire leaves that way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Port {
    Left,
    Right,
}

const GRID: f64 = 20.0;
const PAD: f64 = 12.0;
/// How far a wire runs straight out of its port before it may turn.
const STUB: f64 = 24.0;
/// A bend costs this many grid steps.
const TURN: u32 = 3;
/// Beyond this many cells the search gives up and the wire draws straight.
const MAX_CELLS: f64 = 120_000.0;
const DX: [isize; 4] = [1, 0, -1, 0];
const DY: [isize; 4] = [0, 1, 0, -1];

/// The corner points of a path from `a` to `b` clear of `boxes`; `None` when blocked or too large.
pub fn route_wire(a: Pt, a_side: Port, b: Pt, b_side: Port, boxes: &[Rect]) -> Option<Vec<Pt>> {
    let stub = |p: Pt, side: Port| Pt { x: p.x + if side == Port::Right { STUB } else { -STUB }, y: p.y };
    let (a1, b1) = (stub(a, a_side), stub(b, b_side));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (a1.x.min(b1.x), a1.y.min(b1.y), a1.x.max(b1.x), a1.y.max(b1.y));
    for r in boxes {
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
        max_x = max_x.max(r.x + r.w);
        max_y = max_y.max(r.y + r.h);
    }
    let margin = GRID * 4.0;
    // The grid lies on the start's row, so the first run needs no straightening.
    let ox = ((min_x - margin - a1.x) / GRID).floor() * GRID + a1.x;
    let oy = ((min_y - margin - a1.y) / GRID).floor() * GRID + a1.y;
    let cols = ((max_x + margin - ox) / GRID).ceil() + 1.0;
    let rows = ((max_y + margin - oy) / GRID).ceil() + 1.0;
    if !(cols * rows <= MAX_CELLS) || cols < 1.0 || rows < 1.0 {
        return None;
    }
    let (cols, rows) = (cols as usize, rows as usize);
    let mut blocked = vec![false; cols * rows];
    for r in boxes {
        let i0 = ((r.x - PAD - ox) / GRID).ceil().max(0.0) as usize;
        let i1 = ((r.x + r.w + PAD - ox) / GRID).floor().min((cols - 1) as f64);
        let j0 = ((r.y - PAD - oy) / GRID).ceil().max(0.0) as usize;
        let j1 = ((r.y + r.h + PAD - oy) / GRID).floor().min((rows - 1) as f64);
        if i1 < i0 as f64 || j1 < j0 as f64 {
            continue;
        }
        for j in j0..=j1 as usize {
            blocked[j * cols + i0..=j * cols + i1 as usize].fill(true);
        }
    }
    let cell_of = |p: Pt| {
        let i = ((p.x - ox) / GRID).round().clamp(0.0, (cols - 1) as f64) as usize;
        let j = ((p.y - oy) / GRID).round().clamp(0.0, (rows - 1) as f64) as usize;
        j * cols + i
    };
    let (start, goal) = (cell_of(a1), cell_of(b1));
    blocked[start] = false;
    blocked[goal] = false;
    let start_dir = if a_side == Port::Right { 0 } else { 2 };
    // The last run enters `b` from its outward side.
    let end_dir = if b_side == Port::Right { 2 } else { 0 };

    let states = cols * rows * 4;
    let mut g = vec![u32::MAX; states];
    let mut from = vec![usize::MAX; states];
    let h = |cell: usize| ((cell % cols).abs_diff(goal % cols) + (cell / cols).abs_diff(goal / cols)) as u32;
    let s0 = start * 4 + start_dir;
    g[s0] = 0;
    // (priority, order of entry, state): equal priorities leave in the order they came.
    let mut heap = BinaryHeap::from([Reverse((h(start), 0u32, s0))]);
    let mut order = 0;
    let mut best = u32::MAX;
    let mut best_state = None;
    while let Some(Reverse((f, _, s))) = heap.pop() {
        if f >= best {
            break;
        }
        let (cell, dir) = (s / 4, s % 4);
        let cost = g[s];
        if cell == goal {
            let total = cost + if dir == end_dir { 0 } else { TURN };
            if total < best {
                best = total;
                best_state = Some(s);
            }
            continue;
        }
        let (i, j) = (cell % cols, cell / cols);
        for d in 0..4 {
            if d == dir ^ 2 {
                continue; // no doubling back
            }
            let (Some(ni), Some(nj)) = (i.checked_add_signed(DX[d]), j.checked_add_signed(DY[d])) else { continue };
            if ni >= cols || nj >= rows || blocked[nj * cols + ni] {
                continue;
            }
            let next = nj * cols + ni;
            let ns = next * 4 + d;
            let nc = cost + 1 + if d == dir { 0 } else { TURN };
            if nc >= g[ns] {
                continue;
            }
            g[ns] = nc;
            from[ns] = s;
            order += 1;
            heap.push(Reverse((nc + h(next), order, ns)));
        }
    }
    let mut s = best_state?;
    let mut cells = vec![s / 4];
    while from[s] != usize::MAX {
        s = from[s];
        cells.push(s / 4);
    }
    cells.reverse();
    let mut pts: Vec<Pt> = cells.iter().map(|&c| Pt { x: ox + (c % cols) as f64 * GRID, y: oy + (c / cols) as f64 * GRID }).collect();
    // The last run lands on `b`'s own row: move the grid points of that run onto it.
    let last_y = pts.last()?.y;
    for p in pts.iter_mut().rev().take_while(|p| p.y == last_y) {
        p.y = b.y;
    }
    pts.insert(0, a);
    pts.push(b);
    Some(corners(&pts))
}

/// Only the points where the path turns, with its two ends.
pub fn corners(pts: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for &p in pts {
        if out.last() == Some(&p) {
            continue;
        }
        let n = out.len();
        if n >= 2 && ((out[n - 2].x == out[n - 1].x && out[n - 1].x == p.x) || (out[n - 2].y == out[n - 1].y && out[n - 1].y == p.y)) {
            out[n - 1] = p;
        } else {
            out.push(p);
        }
    }
    out
}

/// The point halfway along the path.
pub fn midpoint(pts: &[Pt]) -> Pt {
    let length = |w: &[Pt]| (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
    let mut left: f64 = pts.windows(2).map(length).sum::<f64>() / 2.0;
    for w in pts.windows(2) {
        let len = length(w);
        if len >= left && len > 0.0 {
            return Pt { x: w[0].x + (w[1].x - w[0].x) * left / len, y: w[0].y + (w[1].y - w[0].y) * left / len };
        }
        left -= len;
    }
    pts.first().copied().unwrap_or(Pt { x: 0.0, y: 0.0 })
}
