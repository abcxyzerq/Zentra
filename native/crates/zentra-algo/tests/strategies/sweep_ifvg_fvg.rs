//! sweep-ifvg-fvg.js

use zentra_algo::script::*;

use super::*;

#[derive(Clone, Copy)]
struct Swing {
    price: f64,
    bar: usize,
}

#[derive(Clone, Copy)]
struct Gap {
    top: f64,
    bottom: f64,
    bar: usize,
    end: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Swept,
    Inverted,
    Fvg,
}

#[derive(Clone, Copy)]
struct Setup {
    stage: Stage,
    swing: Swing,
    sweep_bar: usize,
    sweep: f64,
    ifvg: Gap,
    fvg: Gap,
    formed: usize,
}

struct Side<'a> {
    view: View<'a>,
    swing: Option<Swing>,
    against: Vec<Gap>,
    setup: Option<Setup>,
}

struct Trade<'a> {
    side: View<'a>,
    entry: f64,
    stop: f64,
    target: f64,
    bar: usize,
}

const ZONE_UP: &str = "rgba(8, 153, 129, 0.18)";
const ZONE_DOWN: &str = "rgba(242, 54, 69, 0.18)";

fn draw_setup(cx: &mut ScriptRun, s: View, st: &Setup, i: usize) -> Result<(), ScriptError> {
    let up = s.dir > 0.0;
    let (main, zone) = if up { (UP, ZONE_UP) } else { (DOWN, ZONE_DOWN) };
    cx.draw_box(st.swing.bar as f64, st.sweep_bar as f64, s.real(st.swing.price), s.real(st.swing.price), paint(CLEAR, main, if up { "SSL" } else { "BSL" }))?;
    cx.label(st.sweep_bar as f64, s.real(st.sweep), "Sweep", tag(up, main))?;
    cx.draw_box(st.ifvg.bar as f64 - 1.0, st.ifvg.end as f64, s.real(st.ifvg.top), s.real(st.ifvg.bottom), paint("rgba(120, 123, 134, 0.22)", "#787b86", "IFVG"))?;
    cx.draw_box(st.fvg.bar as f64 - 1.0, i as f64, s.real(st.fvg.top), s.real(st.fvg.bottom), paint(zone, main, "FVG"))?;
    cx.label(i as f64, s.real(s.lo(i)), "Retest", tag(up, main))
}

fn draw_trade(cx: &mut ScriptRun, t: &Trade, end: usize) -> Result<(), ScriptError> {
    let (s, from) = (t.side, t.bar as f64 + 1.0);
    cx.draw_box(from, end as f64, s.real(t.entry), s.real(t.target), paint("rgba(8, 153, 129, 0.12)", "", ""))?;
    cx.draw_box(from, end as f64, s.real(t.entry), s.real(t.stop), paint("rgba(242, 54, 69, 0.12)", "", ""))
}

fn is_swing_low(s: View, j: usize, pivot: usize) -> bool {
    (j - pivot..=j + pivot).all(|k| k == j || if k < j { s.lo(k) > s.lo(j) } else { s.lo(k) >= s.lo(j) })
}

pub fn strategy(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    let data = cx.data;
    cx.strategy("Sweep · IFVG · FVG retest", Some(true), Some(0.01));
    let pivot = number(cx, "pivot", 5)? as usize;
    let max_bars = number(cx, "maxBars", 30)? as usize;
    let stop_at = text(cx, "stop", "Sweep extreme", &["Sweep extreme", "FVG edge"])?;
    let rr = number(cx, "rr", 2.0)?;

    let n = data.close.len();
    let (mut signal, mut sl, mut tp) = (vec![None; n], vec![None; n], vec![None; n]);
    let mut sides = [1.0, -1.0].map(|dir| Side { view: View { dir, data }, swing: None, against: Vec::new(), setup: None });
    let mut trade: Option<Trade> = None;

    for i in 0..n {
        if let Some(t) = &trade
            && i > t.bar
            && (t.side.lo(i) <= t.stop || t.side.hi(i) >= t.target)
        {
            draw_trade(cx, t, i)?;
            signal[i] = Some(0.0);
            trade = None;
        }

        for side in &mut sides {
            let s = side.view;
            if let Some(j) = i.checked_sub(pivot)
                && j >= pivot
                && is_swing_low(s, j, pivot)
            {
                side.swing = Some(Swing { price: s.lo(j), bar: j });
            }
            if side.setup.is_some_and(|st| i - st.sweep_bar > max_bars) {
                side.setup = None;
            }
            match side.setup {
                None => {
                    if let Some(swing) = side.swing
                        && s.lo(i) < swing.price
                        && s.cl(i) > swing.price
                    {
                        let none = Gap { top: 0.0, bottom: 0.0, bar: 0, end: 0 };
                        side.setup = Some(Setup { stage: Stage::Swept, swing, sweep_bar: i, sweep: s.lo(i), ifvg: none, fvg: none, formed: 0 });
                        side.swing = None;
                    }
                }
                Some(mut st) if st.stage == Stage::Swept => {
                    if s.lo(i) < st.sweep {
                        st.sweep = s.lo(i);
                    }
                    if let Some(gap) = side.against.iter().find(|g| s.cl(i) > g.top) {
                        st.stage = Stage::Inverted;
                        st.ifvg = Gap { end: i, ..*gap };
                    }
                    side.setup = Some(st);
                }
                Some(st) if s.lo(i) < st.sweep => side.setup = None,
                Some(st) if st.stage == Stage::Fvg && i > st.formed => {
                    if s.cl(i) < st.fvg.bottom {
                        side.setup = None;
                    } else if s.lo(i) <= st.fvg.top {
                        let entry = s.cl(i);
                        let stop = if stop_at == "FVG edge" { st.fvg.bottom } else { st.sweep };
                        let risk = entry - stop;
                        if trade.is_none() && risk > 0.0 {
                            let target = entry + rr * risk;
                            signal[i] = Some(s.dir);
                            sl[i] = Some(s.real(stop));
                            tp[i] = Some(s.real(target));
                            draw_setup(cx, s, &st, i)?;
                            trade = Some(Trade { side: s, entry, stop, target, bar: i });
                        }
                        side.setup = None;
                    }
                }
                Some(_) => {}
            }

            if let Some(st) = &mut side.setup
                && st.stage == Stage::Inverted
                && i >= 2
                && s.lo(i) > s.hi(i - 2)
            {
                st.stage = Stage::Fvg;
                st.fvg = Gap { top: s.lo(i), bottom: s.hi(i - 2), bar: i - 1, end: i };
                st.formed = i;
            }
            if i >= 2 && s.hi(i) < s.lo(i - 2) {
                side.against.push(Gap { top: s.lo(i - 2), bottom: s.hi(i), bar: i - 1, end: i });
            }
            side.against.retain(|g| i - g.bar <= max_bars && s.cl(i) <= g.top);
        }
    }
    if let Some(t) = &trade {
        draw_trade(cx, t, n - 1)?;
    }
    cx.target(&signal, TargetOptions { sl: Some(sl), tp: Some(tp), volume: None })
}
