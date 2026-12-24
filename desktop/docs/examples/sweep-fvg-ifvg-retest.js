// Liquidity sweep → fair value gap, or its inversion → retest, reward to risk 1:2.
//
// After a sweep of the last swing low (wick below, close back above), the first bullish fair
// value gap within `sweepWindow` bars becomes the setup:
//   - price comes back into it and closes above its middle → long, stop at the sweep low;
//   - a close below it first turns it into an inverse gap: price coming back into it and
//     closing below its middle → short, stop at the gap's top.
// A swing high sweep is the mirror image. One setup lives at a time: a new sweep replaces an
// untraded one, and a gap expires `maxGapAge` bars after it formed. Positions close at their
// stop or target only.
//
// The target is set from the retest bar's close, not from the fill at the next bar's open, so
// the realised reward to risk differs a little from 1:2.
strategy('Sweep · FVG / IFVG retest', { overlay: true, volume: 0.01 });

const pivot = input('pivot', 5, { title: 'Swing pivot strength', min: 2, max: 30 });
const sweepWindow = input('sweepWindow', 20, { title: 'Bars allowed after sweep', min: 1, max: 200 });
const maxGapAge = input('maxGapAge', 50, { title: 'Maximum FVG / IFVG age', min: 1, max: 500 });
const rr = 2;

const UP = '#089981';
const DOWN = '#f23645';
const INVERTED = '#ff9800';
const zone = (c) => c + '2e';

const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);

function isPivot(j, hi) {
    for (let k = j - pivot; k <= j + pivot; k++) {
        if (k === j) continue;
        const a = hi ? high[k] : -low[k];
        const c = hi ? high[j] : -low[j];
        if (k < j ? a >= c : a > c) return false;
    }
    return true;
}

let swingHigh = null;
let swingLow = null;
let armed = 0; // direction of the last sweep still looking for its gap
let sweepBar = -1;
let sweepExtreme = null;
let gap = null; // { dir, top, bottom, bar, inverse, invertedBar }
let trade = null; // { dir, stop, target, bar }

function drawGap(g, end) {
    const color = g.inverse ? INVERTED : g.dir > 0 ? UP : DOWN;
    box(g.bar - 1, end, g.top, g.bottom, { color: zone(color), border: color, text: g.inverse ? 'IFVG' : 'FVG', textColor: color });
}

for (let i = 0; i < n; i++) {
    if (trade && i > trade.bar) {
        const hitStop = trade.dir > 0 ? low[i] <= trade.stop : high[i] >= trade.stop;
        const hitTarget = trade.dir > 0 ? high[i] >= trade.target : low[i] <= trade.target;
        if (hitStop || hitTarget) {
            signal[i] = 0;
            trade = null;
        }
    }

    // Swing levels, known `pivot` bars late.
    const j = i - pivot;
    if (j >= pivot) {
        if (isPivot(j, true)) swingHigh = { price: high[j], bar: j, swept: false };
        if (isPivot(j, false)) swingLow = { price: low[j], bar: j, swept: false };
    }

    const bearSweep = !!swingHigh && !swingHigh.swept && high[i] > swingHigh.price && close[i] < swingHigh.price;
    const bullSweep = !!swingLow && !swingLow.swept && low[i] < swingLow.price && close[i] > swingLow.price;
    if (bearSweep) swingHigh.swept = true;
    if (bullSweep) swingLow.swept = true;

    // A fresh, unambiguous sweep replaces an untraded setup.
    if (bullSweep !== bearSweep) {
        const dir = bullSweep ? 1 : -1;
        const level = bullSweep ? swingLow : swingHigh;
        armed = dir;
        sweepBar = i;
        sweepExtreme = bullSweep ? low[i] : high[i];
        if (gap) drawGap(gap, i);
        gap = null;
        box(level.bar, i, level.price, level.price, { color: 'rgba(0, 0, 0, 0)', border: dir > 0 ? UP : DOWN, text: dir > 0 ? 'SSL' : 'BSL', textColor: dir > 0 ? UP : DOWN });
        label(i, sweepExtreme, 'Sweep', { style: dir > 0 ? 'up' : 'down', color: dir > 0 ? UP : DOWN, textColor: '#ffffff', size: 'tiny' });
    }
    if (armed && i - sweepBar > sweepWindow) armed = 0;

    // The first gap in the sweep's direction becomes the setup.
    if (!gap && armed && i > sweepBar && i >= 2) {
        if (armed > 0 && low[i] > high[i - 2]) gap = { dir: 1, top: low[i], bottom: high[i - 2], bar: i - 1, formed: i, inverse: false };
        else if (armed < 0 && high[i] < low[i - 2]) gap = { dir: -1, top: low[i - 2], bottom: high[i], bar: i - 1, formed: i, inverse: false };
        if (gap) armed = 0;
    }

    if (!gap) continue;

    // A close through the gap inverts it, once.
    if (!gap.inverse && i > gap.formed && (gap.dir > 0 ? close[i] < gap.bottom : close[i] > gap.top)) {
        gap.inverse = true;
        gap.invertedBar = i;
    }
    if (i - gap.formed > maxGapAge) {
        drawGap(gap, i);
        gap = null;
        continue;
    }

    const dir = gap.inverse ? -gap.dir : gap.dir;
    const touched = low[i] <= gap.top && high[i] >= gap.bottom;
    const eligible = touched && i > (gap.inverse ? gap.invertedBar : gap.formed);
    const stop = gap.inverse ? (gap.dir > 0 ? gap.top : gap.bottom) : sweepExtreme;
    const mid = (gap.top + gap.bottom) / 2;
    const entry = close[i];
    if (eligible && (dir > 0 ? entry > mid && entry > stop : entry < mid && entry < stop)) {
        if (!trade) {
            const target = entry + rr * (entry - stop);
            signal[i] = dir;
            sl[i] = stop;
            tp[i] = target;
            trade = { dir, stop, target, bar: i };
            label(i, dir > 0 ? low[i] : high[i], 'Retest', { style: dir > 0 ? 'up' : 'down', color: dir > 0 ? UP : DOWN, textColor: '#ffffff' });
        }
        drawGap(gap, i);
        gap = null;
    }
}
if (gap) drawGap(gap, n - 1);

target(signal, { sl, tp });
