// New York open breakout, with the daily trend.
//
// Long setup (a short is its mirror image), at most one trade a day, Monday to Friday:
//   1. Range:  the high and low of the first `rangeMin` minutes from 9:30 New York time.
//   2. Break:  the day's first close outside that range, before `lastEntry`, is above it.
//   3. Trend:  the last closed day is above its `trendLen` EMA, and that EMA is rising.
//              A first break against the trend uses up the day.
//   4. Entry:  the next bar's open. The stop sits `stopFrac` of the way across the range from
//              the broken side (0.5 = its middle, 1 = its far side).
//   5. Exit:   the stop, or `flatAt` New York time. No target: a few long days pay for the many
//              small losses, so expect more losing trades than winning ones.
//
// Use a 15- or 30-minute chart: the range has to start and end on a bar. Days run from 17:00 to
// 17:00 New York time. The stop is close, so % risk sizing opens large positions: a stop narrower
// than `minStopPct` of the price is skipped, because the spread would eat too much of it.
strategy('NY open breakout', { overlay: true, volume: 0.01 });

const rangeMin = input('rangeMin', 30, { title: 'Opening range (minutes)', min: 15, max: 120, step: 15, group: 'Session' });
const lastEntry = input('lastEntry', 13.75, { title: 'Last entry (New York hour)', min: 10, max: 15.5, step: 0.25, group: 'Session' });
const flatAt = input('flatAt', 16, { title: 'Close at (New York hour)', min: 11, max: 16.5, step: 0.25, group: 'Session' });
const trendLen = input('trendLen', 20, { title: 'Daily trend EMA (0 = off)', min: 0, max: 200, group: 'Trend' });
const stopFrac = input('stopFrac', 0.5, { title: 'Stop (share of the range)', min: 0.1, max: 1, step: 0.05, group: 'Risk' });
const minStopPct = input('minStopPct', 0.1, { title: 'Skip if stop is narrower than (% of price)', min: 0, max: 5, step: 0.01, group: 'Risk' });

const OPEN = 9 * 60 + 30;
const DAY_MIN = 1440;
const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const top = new Array(n).fill(null);
const bottom = new Array(n).fill(null);

let barMin = 15;
{
    const steps = [];
    for (let i = 1; i < Math.min(n, 50); i++) steps.push((time[i] - time[i - 1]) / 60_000);
    steps.sort((a, b) => a - b);
    if (steps.length) barMin = steps[steps.length >> 1];
}
if (barMin > 30) throw new Error('NY open breakout needs a 15- or 30-minute chart.');

// Minutes from UTC to New York time, looked up once an hour: daylight saving moves it.
const nyHour = new Intl.DateTimeFormat('en-US', { timeZone: 'America/New_York', hour12: false, hour: '2-digit' });
let offsetHour = null;
let offset = 0;
function nyMinutes(t) {
    const h = Math.floor(t / 3_600_000);
    if (h !== offsetHour) {
        offsetHour = h;
        const diff = (Number(nyHour.format(h * 3_600_000)) % 24) - (((h % 24) + 24) % 24);
        offset = (diff > 0 ? diff - 24 : diff) * 60;
    }
    return t / 60_000 + offset;
}

const alpha = 2 / (trendLen + 1);
let ema = null;
let closedDays = 0;
let trend = 0; // of the last closed day: 1 up, -1 down, 0 neither
let tradeDay = null; // changes at 17:00
let day = null; // changes at midnight
let hi = -Infinity;
let lo = Infinity;
let broke = false;
let inTrade = false;

for (let i = 0; i < n; i++) {
    const ny = nyMinutes(time[i]);
    const td = Math.floor((ny + 7 * 60) / DAY_MIN);
    if (tradeDay !== null && td !== tradeDay) {
        const c = close[i - 1];
        const before = ema;
        ema = ema === null ? c : ema + (c - ema) * alpha;
        closedDays++;
        trend = closedDays <= trendLen / 2 ? 0 : c > ema && ema > before ? 1 : c < ema && ema < before ? -1 : 0;
    }
    tradeDay = td;

    const d = Math.floor(ny / DAY_MIN);
    if (d !== day) {
        // A day cut short (a holiday, missing bars) still ends its trade.
        if (inTrade) signal[i] = 0;
        inTrade = false;
        day = d;
        hi = -Infinity;
        lo = Infinity;
        broke = false;
    }
    const weekday = (((d + 4) % 7) + 7) % 7; // day 0 was a Thursday
    if (weekday === 0 || weekday === 6) continue;

    const m = ny - d * DAY_MIN;
    if (m >= OPEN && m < OPEN + rangeMin) {
        hi = Math.max(hi, high[i]);
        lo = Math.min(lo, low[i]);
        continue;
    }
    if (!(hi > lo) || m < OPEN || m >= flatAt * 60) continue;
    top[i] = hi;
    bottom[i] = lo;

    // The bar that ends at `flatAt` asks for flat, so the position closes at the next open.
    if (m + barMin >= flatAt * 60) {
        if (inTrade) signal[i] = 0;
        inTrade = false;
        continue;
    }
    if (broke || m > lastEntry * 60) continue;
    const dir = close[i] > hi ? 1 : close[i] < lo ? -1 : 0;
    if (!dir) continue;
    broke = true;
    if (trendLen > 0 && trend !== dir) continue;
    const stop = dir > 0 ? hi - stopFrac * (hi - lo) : lo + stopFrac * (hi - lo);
    if (dir * (close[i] - stop) < (minStopPct / 100) * close[i]) continue;
    signal[i] = dir;
    sl[i] = stop;
    inTrade = true;
}

plot(top, 'Range high', { color: '#089981' });
plot(bottom, 'Range low', { color: '#f23645' });
target(signal, { sl });
