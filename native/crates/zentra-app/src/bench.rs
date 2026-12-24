//! `--demo-bench`: drives a demo chart once a frame and prints how evenly the frames came and
//! what they cost. It never talks to a terminal.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde_json::json;
use zentra_chart::ChartInteraction;

use super::*;

const FRAMES: usize = 360;
/// Frames before each part that are not counted.
const WARM: usize = 30;
const PARTS: [&str; 5] = ["crosshair", "pan", "zoom", "price", "glide"];

#[derive(Default)]
pub struct Bench {
    part: usize,
    frame: usize,
    last: Option<Instant>,
    gaps: Vec<f64>,
    update_ns: u64,
    pub view_ns: AtomicU64,
    from: Option<(Instant, f64)>,
}

impl App {
    /// One frame came: count it and cause the next.
    pub(super) fn bench_frame(&mut self, at: Instant) -> Task<Message> {
        let Some(bench) = &mut self.bench else { return Task::none() };
        let gap = bench.last.replace(at).map(|l| at.duration_since(l).as_secs_f64() * 1000.0);
        bench.frame += 1;
        if bench.frame == WARM {
            bench.from = Some((at, zentra_backend::power::cpu_ms().unwrap_or_default()));
            bench.update_ns = 0;
            bench.view_ns.store(0, Ordering::Relaxed);
        } else if bench.frame > WARM {
            bench.gaps.extend(gap);
        }
        if bench.frame == WARM + FRAMES {
            let (from, cpu) = bench.from.take().unwrap_or((at, 0.0));
            let mut gaps = std::mem::take(&mut bench.gaps);
            gaps.sort_by(f64::total_cmp);
            let wall = at.duration_since(from).as_secs_f64() * 1000.0;
            let at = |share: f64| (gaps[((gaps.len() - 1) as f64 * share) as usize] * 100.0).round() / 100.0;
            let each = |ms: f64| (ms / FRAMES as f64 * 100.0).round() / 100.0;
            println!(
                "{}",
                json!({ "part": PARTS[bench.part], "fps": (FRAMES as f64 / wall * 1000.0).round(), "gap_p50": at(0.5), "gap_p99": at(0.99), "gap_max": at(1.0),
                    "late": gaps.iter().filter(|g| **g > gaps[gaps.len() / 2] * 1.5).count(),
                    "cpu_ms": each(zentra_backend::power::cpu_ms().unwrap_or_default() - cpu), "update_ms": each(bench.update_ns as f64 / 1e6), "view_ms": each(bench.view_ns.load(Ordering::Relaxed) as f64 / 1e6),
                    "memory_mb": zentra_backend::power::memory_mb() })
            );
            bench.frame = 0;
            bench.part += 1;
            if bench.part == PARTS.len() {
                return iced::exit();
            }
        }
        let (part, i) = (PARTS[bench.part], bench.frame);
        let started = Instant::now();
        let _ = self.bench_step(part, i);
        let _ = self.after_update();
        if let Some(bench) = &mut self.bench {
            bench.update_ns += started.elapsed().as_nanos() as u64;
        }
        Task::none()
    }

    fn bench_step(&mut self, part: &str, i: usize) -> Task<Message> {
        let (plot_width, plot_height) = self.view_state.last_plot_size;
        let back = (i / 60) % 2 == 1;
        let interaction = match part {
            "crosshair" => {
                let at = iced::Point::new(200.0 + (i % 700) as f32, 200.0 + (i % 300) as f32);
                match zentra_chart::crosshair_at(&self.engine, &self.chart_geometry(), at) {
                    Some(c) => ChartInteraction::CrosshairMoved(c),
                    None => return Task::none(),
                }
            }
            "pan" => ChartInteraction::PanPlot { delta_x: if back { -7.0 } else { 7.0 }, delta_y: 0.0, plot_width, plot_height },
            "zoom" => ChartInteraction::ZoomTime { factor: if back { 0.98 } else { 1.0 / 0.98 }, anchor_x: plot_width, plot_width },
            // A wheel notch four times a second, with the glide between.
            "glide" if i % 30 == 0 => ChartInteraction::ZoomTime { factor: if back { 0.8 } else { 1.25 }, anchor_x: plot_width, plot_width },
            "price" => {
                if let Some(mut bar) = self.engine.series.bars().last().copied() {
                    bar.close = bar.open + (bar.high - bar.low) * f64::from((i % 20) as u8) / 20.0;
                    bar.high = bar.high.max(bar.close);
                    let (symbol, tf) = (self.engine.symbol.ticker.clone(), self.engine.timeframe.clone());
                    self.live_bar(&symbol, &tf, bar);
                    self.flush_live();
                }
                return Task::none();
            }
            _ => return Task::none(),
        };
        self.handle(Message::Chart(interaction))
    }
}
