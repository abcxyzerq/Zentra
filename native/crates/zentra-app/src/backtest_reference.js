// Moving average cross with a stop and a target.
strategy('EMA cross', { overlay: true, volume: 0.1 });

const fast = input('fast', 10, { title: 'Fast EMA', min: 2, max: 50 });
const slow = input('slow', 30, { title: 'Slow EMA', min: 5, max: 200 });
const stopPct = input('stopPct', 0.3, { title: 'Stop (% of price)', min: 0.05, max: 5, group: 'Risk' });
const rr = input('rr', 2, { title: 'Target (multiple of the stop)', min: 0.5, max: 10, group: 'Risk' });

const a = ta.ema(close, fast);
const b = ta.ema(close, slow);
const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);
for (let i = 1; i < n; i++) {
    const up = a[i] > b[i] && a[i - 1] <= b[i - 1];
    const down = a[i] < b[i] && a[i - 1] >= b[i - 1];
    if (!up && !down) continue;
    const dir = up ? 1 : -1;
    const risk = close[i] * stopPct / 100;
    signal[i] = dir;
    sl[i] = close[i] - dir * risk;
    tp[i] = close[i] + dir * risk * rr;
}

plot(a, 'Fast', { color: '#6fa693' });
plot(b, 'Slow', { color: '#b8645f' });
target(signal, { sl, tp });
