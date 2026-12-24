// Liquidity sweep → inverse fair value gap → fair value gap retest.
//
// Long setup (a short is its mirror image):
//   1. Sweep: price wicks below the last swing low and closes back above it.
//   2. IFVG:  a bearish fair value gap is closed through upward, so it inverts.
//   3. FVG:   a bullish fair value gap forms.
//   4. Retest: price comes back into that gap. The position opens at the next bar's open.
// The stop sits beyond the sweep (or the gap's far edge), the target at `rr` times the risk.
// Positions close at their stop or target only. The whole setup must finish within
// `maxBars` bars of the sweep. The chart shows the swept level, the sweep, the IFVG and FVG
// zones and the retest of every setup that opened a position, with its risk and reward.
//
// The entry fills at the next bar's open, not at the gap, so the realised reward to risk
// differs a little from `rr`: the stop and target are set from the retest bar's close.
strategy('Sweep · IFVG · FVG retest', { overlay: true, volume: 0.01 });

const pivot = input('pivot', 5, { title: 'Swing length (bars each side)', min: 1 });
const maxBars = input('maxBars', 30, { title: 'Bars to complete a setup', min: 3 });
const stopAt = input('stop', 'Sweep extreme', { title: 'Stop loss at', options: ['Sweep extreme', 'FVG edge'] });
const rr = input('rr', 2.0, { title: 'Reward to risk', min: 0.5, step: 0.5 });

const COLORS = {
    1: { main: '#089981', zone: 'rgba(8, 153, 129, 0.18)' },
    [-1]: { main: '#f23645', zone: 'rgba(242, 54, 69, 0.18)' },
};
const IFVG = { zone: 'rgba(120, 123, 134, 0.22)', line: '#787b86' };
const REWARD = 'rgba(8, 153, 129, 0.12)';
const RISK = 'rgba(242, 54, 69, 0.12)';

const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);

// Each side sees prices from its own direction: for shorts every price is negated, so the
// same rules (sweep below, close above) read the mirror image.
function makeSide(dir) {
    return {
        dir,
        lo: (i) => (dir > 0 ? low[i] : -high[i]),
        hi: (i) => (dir > 0 ? high[i] : -low[i]),
        cl: (i) => dir * close[i],
        real: (v) => dir * v,
        swing: null, // the last swing low not yet swept: { price, bar }
        against: [], // gaps against this side that a close may invert: { top, bottom, bar }
        setup: null,
    };
}
const sides = [makeSide(1), makeSide(-1)];
let trade = null; // { side, entry, stop, target, bar }

function isSwingLow(s, j) {
    for (let k = j - pivot; k <= j + pivot; k++) {
        if (k === j) continue;
        if (k < j ? s.lo(k) <= s.lo(j) : s.lo(k) < s.lo(j)) return false;
    }
    return true;
}

function drawSetup(s, st, i) {
    const c = COLORS[s.dir];
    box(st.swing.bar, st.sweepBar, s.real(st.swing.price), s.real(st.swing.price), {
        color: 'rgba(0, 0, 0, 0)',
        border: c.main,
        text: s.dir > 0 ? 'SSL' : 'BSL',
        textColor: c.main,
    });
    label(st.sweepBar, s.real(st.sweep), 'Sweep', { style: s.dir > 0 ? 'up' : 'down', color: c.main, textColor: '#ffffff' });
    box(st.ifvg.bar - 1, st.ifvg.end, s.real(st.ifvg.top), s.real(st.ifvg.bottom), { color: IFVG.zone, border: IFVG.line, text: 'IFVG', textColor: IFVG.line });
    box(st.fvg.bar - 1, i, s.real(st.fvg.top), s.real(st.fvg.bottom), { color: c.zone, border: c.main, text: 'FVG', textColor: c.main });
    label(i, s.real(s.lo(i)), 'Retest', { style: s.dir > 0 ? 'up' : 'down', color: c.main, textColor: '#ffffff' });
}

function drawTrade(t, end) {
    const s = t.side;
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

    for (const s of sides) {
        // A swing low is known once `pivot` bars after it have printed.
        const j = i - pivot;
        if (j >= pivot && isSwingLow(s, j)) s.swing = { price: s.lo(j), bar: j };

        let st = s.setup;
        if (st && i - st.sweepBar > maxBars) st = s.setup = null;

        if (!st) {
            if (s.swing && s.lo(i) < s.swing.price && s.cl(i) > s.swing.price) {
                s.setup = { stage: 'swept', swing: s.swing, sweepBar: i, sweep: s.lo(i) };
                s.swing = null;
            }
        } else if (st.stage === 'swept') {
            if (s.lo(i) < st.sweep) st.sweep = s.lo(i);
            const gap = s.against.find((g) => s.cl(i) > g.top);
            if (gap) {
                st.stage = 'inverted';
                st.ifvg = { ...gap, end: i };
            }
        } else if (s.lo(i) < st.sweep) {
            s.setup = null; // a new low past the sweep: the reversal failed
        } else if (st.stage === 'fvg' && i > st.fvg.formed) {
            if (s.cl(i) < st.fvg.bottom) {
                s.setup = null; // closed through the gap: it did not hold
            } else if (s.lo(i) <= st.fvg.top) {
                const entry = s.cl(i);
                const stop = stopAt === 'FVG edge' ? st.fvg.bottom : st.sweep;
                const risk = entry - stop;
                if (!trade && risk > 0) {
                    const target = entry + rr * risk;
                    signal[i] = s.dir;
                    sl[i] = s.real(stop);
                    tp[i] = s.real(target);
                    drawSetup(s, st, i);
                    trade = { side: s, entry, stop, target, bar: i };
                }
                s.setup = null;
            }
        }

        // The gap that confirms the turn: the first one in this side's direction after the inversion.
        st = s.setup;
        if (st && st.stage === 'inverted' && i >= 2 && s.lo(i) > s.hi(i - 2)) {
            st.stage = 'fvg';
            st.fvg = { top: s.lo(i), bottom: s.hi(i - 2), bar: i - 1, formed: i };
        }

        // Gaps against this side: kept until a close inverts them or they grow old.
        if (i >= 2 && s.hi(i) < s.lo(i - 2)) s.against.push({ top: s.lo(i - 2), bottom: s.hi(i), bar: i - 1 });
        s.against = s.against.filter((g) => i - g.bar <= maxBars && s.cl(i) <= g.top);
    }
}
if (trade) drawTrade(trade, n - 1);

target(signal, { sl, tp });
