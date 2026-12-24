// High volume node (HVN) absorption bounce.
//
// Long setup (a short is its mirror image):
//   1. Touch:      price comes down from above and trades into an HVN (low at or under it).
//   2. Absorption: the touching bar closes back above the HVN and shows either
//                  - heavy volume on a small body (volume >= `volMult` × average, body <= `bodyAtr` × ATR), or
//                  - a long lower wick (>= `wickPct` of the bar's range) on above-average volume.
//   3. Entry:      the position opens at the next bar's open.
// The stop sits under the absorption bar's low (plus `stopAtr` × ATR), the target at the
// nearest HVN above the absorption bar's close. No HVN above: no trade.
// Positions close at their stop or target only.
//
// HVNs are the peaks of a volume profile: price rows whose volume tops the `span` rows on
// each side and reaches `hvnMin` times the average row. The profile is one of
//   - Rolling:       the `lookback` bars before the current one, updated every bar;
//   - Previous day:  the previous day's bars (bar time, UTC days), fixed through the day;
//   - Previous week: the previous week's bars (Monday to Sunday), fixed through the week.
// The first day or week in the data is usually cut short, so its profile is never traded.
// Each bar's volume spreads over the rows its range covers.
strategy('HVN absorption', { overlay: true, volume: 0.01 });

const source = input('source', 'Rolling', { title: 'Profile', options: ['Rolling', 'Previous day', 'Previous week'], group: 'Profile' });
const lookback = input('lookback', 200, { title: 'Rolling bars', min: 20, group: 'Profile' });
const rows = input('rows', 50, { title: 'Price rows', min: 10, max: 500, group: 'Profile' });
const span = input('span', 2, { title: 'HVN peak width (rows each side)', min: 1, group: 'Profile' });
const hvnMin = input('hvnMin', 1.5, { title: 'HVN min volume (× average row)', min: 0, step: 0.1, group: 'Profile' });
const volLen = input('volLen', 20, { title: 'Volume average length', min: 2, group: 'Absorption' });
const volMult = input('volMult', 1.5, { title: 'Heavy volume (× average)', min: 1, step: 0.1, group: 'Absorption' });
const bodyAtr = input('bodyAtr', 0.5, { title: 'Small body (× ATR)', min: 0, step: 0.05, group: 'Absorption' });
const wickPct = input('wickPct', 0.5, { title: 'Long wick (share of range)', min: 0.1, max: 1, step: 0.05, group: 'Absorption' });
const atrLen = input('atrLen', 14, { title: 'ATR length', min: 1, group: 'Risk' });
const stopAtr = input('stopAtr', 0.1, { title: 'Stop buffer (× ATR)', min: 0, step: 0.05, group: 'Risk' });

const COLORS = {
    1: { main: '#089981' },
    [-1]: { main: '#f23645' },
};
const HVN_LINE = '#f0b90b';
const REWARD = 'rgba(8, 153, 129, 0.12)';
const RISK = 'rgba(242, 54, 69, 0.12)';
const DAY = 86_400_000;

const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);
const atr = ta.atr(atrLen);
const avgVol = ta.sma(volume, volLen);
const bins = new Float64Array(rows);

/** Add `v` spread evenly over the prices `l` to `h` to the rows of `arr`, which start at `base`, each `step` wide. */
function spread(arr, base, step, l, h, v) {
    const last = arr.length - 1;
    const a = Math.max(0, Math.min(last, Math.floor((l - base) / step)));
    const b = Math.max(0, Math.min(last, Math.floor((h - base) / step)));
    if (a === b) {
        arr[a] += v;
        return;
    }
    const range = h - l;
    for (let r = a; r <= b; r++) {
        const overlap = Math.min(h, base + (r + 1) * step) - Math.max(l, base + r * step);
        if (overlap > 0) arr[r] += (v * overlap) / range;
    }
}

/** HVN prices (row middles, ascending) of the profile of bars `from` to `to - 1`. */
function hvns(from, to) {
    let lo = Infinity;
    let hi = -Infinity;
    for (let k = from; k < to; k++) {
        if (low[k] < lo) lo = low[k];
        if (high[k] > hi) hi = high[k];
    }
    if (!(hi > lo)) return [];
    const size = (hi - lo) / rows;
    bins.fill(0);
    let total = 0;
    for (let k = from; k < to; k++) {
        const v = volume[k];
        if (!(v > 0)) continue;
        total += v;
        spread(bins, lo, size, low[k], high[k], v);
    }
    return peaks(lo, size, total);
}

// The rolling profile keeps each bar's volume on a fixed fine price grid, so each step adds one
// bar and drops one instead of rebuilding the window. The fine cells then fold into `rows` rows
// over the window's range. A cell is a quarter of the row of a narrow window (the 10th percentile
// of a sample of window ranges), so folding moves volume by at most about a quarter row.
let fine = null;
let fineBase = 0;
let fineStep = 1;
let fineTotal = 0;
if (source === 'Rolling' && n > lookback) {
    let mn = Infinity;
    let mx = -Infinity;
    for (let k = 0; k < n; k++) {
        if (low[k] < mn) mn = low[k];
        if (high[k] > mx) mx = high[k];
    }
    const every = Math.max(1, Math.floor((n - lookback) / 1000));
    const widths = [];
    for (let i = lookback; i < n; i += every) {
        let lo = Infinity;
        let hi = -Infinity;
        for (let k = i - lookback; k < i; k++) {
            if (low[k] < lo) lo = low[k];
            if (high[k] > hi) hi = high[k];
        }
        if (hi > lo) widths.push(hi - lo);
    }
    widths.sort((x, y) => x - y);
    const width = mx - mn;
    fineStep = widths.length ? widths[Math.floor(widths.length / 10)] / rows / 4 : 0;
    if (!(fineStep > 0)) fineStep = width / 10_000 || 1;
    fineStep = Math.max(fineStep, width / 2_000_000); // caps the grid at 2 million cells
    fineBase = mn;
    fine = new Float64Array(Math.floor(width / fineStep) + 1);
}
// Bars of the window in order of rising low and falling high: the front holds its low and high.
const minQ = [];
const maxQ = [];
let minHead = 0;
let maxHead = 0;

/** Move the rolling window to bars `i - lookback` to `i - 1`: add bar `i - 1`, drop the one before the window. */
function slide(i) {
    const k = i - 1;
    if (volume[k] > 0) {
        spread(fine, fineBase, fineStep, low[k], high[k], volume[k]);
        fineTotal += volume[k];
    }
    while (minQ.length > minHead && low[minQ[minQ.length - 1]] >= low[k]) minQ.pop();
    minQ.push(k);
    while (maxQ.length > maxHead && high[maxQ[maxQ.length - 1]] <= high[k]) maxQ.pop();
    maxQ.push(k);
    const out = k - lookback;
    if (out >= 0 && volume[out] > 0) {
        spread(fine, fineBase, fineStep, low[out], high[out], -volume[out]);
        fineTotal -= volume[out];
    }
    while (minQ[minHead] <= out) minHead++;
    while (maxQ[maxHead] <= out) maxHead++;
}

/** HVN prices of the rolling window, folded from the fine grid. */
function rollingHvns() {
    const lo = low[minQ[minHead]];
    const hi = high[maxQ[maxHead]];
    if (!(hi > lo)) return [];
    const size = (hi - lo) / rows;
    bins.fill(0);
    const a = Math.max(0, Math.floor((lo - fineBase) / fineStep));
    const b = Math.min(fine.length - 1, Math.floor((hi - fineBase) / fineStep));
    const residue = 1e-9 * fineTotal; // what adding and dropping the same bar can leave behind
    for (let f = a; f <= b; f++) {
        const v = fine[f];
        if (!(v > residue)) continue;
        const l = Math.max(lo, fineBase + f * fineStep);
        spread(bins, lo, size, l, Math.max(l, Math.min(hi, fineBase + (f + 1) * fineStep)), v);
    }
    return peaks(lo, size, fineTotal);
}

/** The peaks of the profile in `bins`, whose rows start at `lo`, each `size` wide. */
function peaks(lo, size, total) {
    const floor = (hvnMin * total) / rows;
    const out = [];
    for (let r = 0; r < rows; r++) {
        if (!(bins[r] > 0) || bins[r] < floor) continue;
        let peak = true;
        for (let j = r - span; j <= r + span && peak; j++) {
            if (j === r || j < 0 || j >= rows) continue;
            // A flat top counts once: its lowest row.
            if (j < r ? bins[j] >= bins[r] : bins[j] > bins[r]) peak = false;
        }
        if (peak) out.push(lo + (r + 0.5) * size);
    }
    return out;
}

const periodOf = source === 'Previous week' ? (t) => Math.floor((t / DAY + 3) / 7) : (t) => Math.floor(t / DAY);

// Each side sees prices from its own direction: for shorts every price is negated, so the
// same rules (touch from above, close back above) read the mirror image.
function makeSide(dir) {
    return {
        dir,
        lo: (i) => (dir > 0 ? low[i] : -high[i]),
        hi: (i) => (dir > 0 ? high[i] : -low[i]),
        op: (i) => dir * open[i],
        cl: (i) => dir * close[i],
        real: (v) => dir * v,
    };
}
const sides = [makeSide(1), makeSide(-1)];
let trade = null; // { side, entry, stop, target, bar, level }
let levels = []; // HVN prices the current bar trades against, ascending
let levelsFrom = 0; // first bar of the profile behind `levels`
let period = null; // { key, start, prev } for the day or week profiles
let periods = 0;

function drawTrade(t, end) {
    const s = t.side;
    const c = COLORS[s.dir];
    box(t.bar, end, t.level, t.level, { color: 'rgba(0, 0, 0, 0)', border: HVN_LINE, text: 'HVN', textColor: HVN_LINE });
    label(t.bar, s.real(s.lo(t.bar)), 'Absorption', { style: s.dir > 0 ? 'up' : 'down', color: c.main, textColor: '#ffffff' });
    box(t.bar + 1, end, s.real(t.entry), s.real(t.target), { color: REWARD });
    box(t.bar + 1, end, s.real(t.entry), s.real(t.stop), { color: RISK });
}

for (let i = 0; i < n; i++) {
    // The open position closes at its stop or target; then the strategy wants to be flat.
    if (trade && i > trade.bar) {
        const s = trade.side;
        if (s.lo(i) <= trade.stop || s.hi(i) >= trade.target) {
            drawTrade(trade, i);
            signal[i] = 0;
            trade = null;
        }
    }

    // The profile only ever holds bars before this one.
    if (source === 'Rolling') {
        if (i >= 1 && fine) slide(i);
        if (i < lookback) continue;
        levelsFrom = i - lookback;
        levels = rollingHvns();
    } else {
        const key = periodOf(time[i]);
        if (!period || key !== period.key) {
            if (period) {
                periods++;
                levelsFrom = period.start;
                levels = periods >= 2 ? hvns(period.start, i) : [];
            }
            period = { key, start: i };
        }
    }
    if (trade || i < 1 || levels.length === 0 || atr[i] == null || avgVol[i - 1] == null) continue;

    for (const s of sides) {
        const own = s.dir > 0 ? levels : levels.map((v) => -v).reverse(); // ascending for this side
        // The deepest HVN the bar touched, coming from above and closing back above it.
        const level = own.find((v) => s.lo(i) <= v && v < s.cl(i) && s.cl(i - 1) > v);
        if (level === undefined) continue;

        const range = s.hi(i) - s.lo(i);
        const body = Math.abs(s.cl(i) - s.op(i));
        const wick = Math.min(s.op(i), s.cl(i)) - s.lo(i);
        const heavy = volume[i] >= volMult * avgVol[i - 1] && body <= bodyAtr * atr[i];
        const rejected = range > 0 && wick >= wickPct * range && volume[i] > avgVol[i - 1];
        if (!heavy && !rejected) continue;

        const entry = s.cl(i);
        const stop = s.lo(i) - stopAtr * atr[i];
        const target = own.find((v) => v > entry);
        if (target === undefined || !(entry > stop)) continue;

        signal[i] = s.dir;
        sl[i] = s.real(stop);
        tp[i] = s.real(target);
        trade = { side: s, entry, stop, target, bar: i, level: s.real(level) };
        break;
    }
}
if (trade) drawTrade(trade, n - 1);

// The HVNs the last bar trades against.
for (const v of levels) box(levelsFrom, n - 1, v, v, { color: 'rgba(0, 0, 0, 0)', border: HVN_LINE });

target(signal, { sl, tp });
