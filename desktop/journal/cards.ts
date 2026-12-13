import { money } from '../lib/format';
import { dailySummary, dayKey, equityCurve, journalStats, type JournalTrade } from './model';

// The journal's cards as pictures, for the Telegram bot: an SVG drawn from the figures, which
// `cardPng` turns into a PNG. The SVG is plain text, so what a card shows is testable without a page.

/** An SVG picture and its size in CSS pixels. */
export interface Card {
    svg: string;
    width: number;
    height: number;
}

const W = 960;
const PAD = 40;
const C = { bg: '#000', card: '#0a0a0b', tile: '#111114', line: '#2a2b30', fg: '#d1d4dc', bright: '#f0f3fa', muted: '#868a96', profit: '#089981', loss: '#f23645', accent: '#2962ff' };
const SANS = "'Segoe UI', system-ui, -apple-system, sans-serif";
const SERIF = "Georgia, 'Times New Roman', serif";

const esc = (s: string): string => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
const toneOf = (n: number): string => (n > 0 ? C.profit : n < 0 ? C.loss : C.bright);
export const signedMoney = (n: number): string => `${n > 0 ? '+' : n < 0 ? '−' : ''}${money(Math.abs(n))}`;
const pct = (n: number | null): string => (n === null ? '—' : `${(n * 100).toFixed(1)}%`);
const fixed = (n: number | null, unit = ''): string => (n === null ? '—' : `${n < 0 ? '−' : ''}${Math.abs(n).toFixed(2)}${unit}`);
const dayLabel = (t: number): string => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
const clock = (t: number): string => new Date(t).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });

interface TextStyle {
    size?: number;
    weight?: number;
    fill?: string;
    anchor?: 'start' | 'middle' | 'end';
    spacing?: number;
    opacity?: number;
}

function text(x: number, y: number, s: string, o: TextStyle = {}): string {
    const extra = `${o.spacing ? ` letter-spacing="${o.spacing}"` : ''}${o.opacity ? ` opacity="${o.opacity}"` : ''}`;
    return `<text x="${x}" y="${y}" font-family="${SANS}" font-size="${o.size ?? 14}" font-weight="${o.weight ?? 400}" fill="${o.fill ?? C.fg}" text-anchor="${o.anchor ?? 'start'}"${extra}>${esc(s)}</text>`;
}
const label = (x: number, y: number, s: string, anchor: TextStyle['anchor'] = 'start'): string => text(x, y, s.toUpperCase(), { size: 12, weight: 600, fill: C.muted, spacing: 1.3, anchor });

/** A large amount with its cents faded, as the journal shows net P&L. */
function bigMoney(x: number, y: number, n: number, size: number): string {
    const [whole, cents = '00'] = signedMoney(n).split('.');
    return `<text x="${x}" y="${y}" font-family="${SANS}" font-size="${size}" font-weight="600" fill="${toneOf(n)}" letter-spacing="-1">${esc(whole!)}<tspan opacity="0.55">.${cents}</tspan></text>`;
}

/** A thin bar filled to `share` (0..1). */
function meter(x: number, y: number, w: number, share: number, fill = C.accent): string {
    const s = Math.min(1, Math.max(0, share));
    return `<rect x="${x}" y="${y}" width="${w}" height="5" rx="2.5" fill="${C.line}"/>${s > 0 ? `<rect x="${x}" y="${y}" width="${(w * s).toFixed(1)}" height="5" rx="2.5" fill="${fill}"/>` : ''}`;
}

/** The picture around a card's body: its title, a note at the right of the title, and the journal's mark. */
function frame(height: number, title: string, note: string, body: string): Card {
    const brand = `<text x="${W - PAD}" y="${height - 30}" text-anchor="end" font-size="15" fill="${C.muted}"><tspan font-family="${SANS}" font-weight="600">Zentra </tspan><tspan font-family="${SERIF}" font-style="italic">Journal</tspan></text>`;
    const svg = [
        `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${height}" viewBox="0 0 ${W} ${height}">`,
        `<rect width="${W}" height="${height}" fill="${C.bg}"/>`,
        `<rect x="12.5" y="12.5" width="${W - 25}" height="${height - 25}" rx="18" fill="${C.card}" stroke="${C.line}"/>`,
        label(PAD, 56, title),
        note ? text(W - PAD, 56, note, { size: 13, fill: C.muted, anchor: 'end' }) : '',
        body,
        brand,
        '</svg>',
    ].join('');
    return { svg, width: W, height };
}

/** The running net P&L as a line over an area that runs to zero, green over zero and red under it,
 *  with the high, zero and low at the right. */
function curve(points: Array<{ x: number; y: number }>, box: { x: number; y: number; w: number; h: number }): string {
    if (!points.length) return '';
    const pts = points.length === 1 ? [{ x: points[0]!.x - 1, y: 0 }, points[0]!] : [{ x: points[0]!.x, y: 0 }, ...points];
    const x0 = pts[0]!.x;
    const x1 = pts[pts.length - 1]!.x;
    const lo = Math.min(0, ...pts.map((p) => p.y));
    const hi = Math.max(0, ...pts.map((p) => p.y));
    const span = hi - lo || 1;
    const px = (x: number): number => box.x + ((x - x0) / (x1 - x0 || 1)) * box.w;
    const py = (y: number): number => box.y + ((hi - y) / span) * box.h;
    const line = pts.map((p, i) => `${i ? 'L' : 'M'}${px(p.x).toFixed(1)} ${py(p.y).toFixed(1)}`).join('');
    const zero = py(0).toFixed(1);
    const area = `${line}L${px(x1).toFixed(1)} ${zero}L${px(x0).toFixed(1)} ${zero}Z`;
    const ax = box.x + box.w + 14;
    // Each half is the same line and area clipped at zero, its fade densest away from zero.
    const halves = (['up', 'down'] as const).map((side) => {
        const up = side === 'up';
        const color = up ? C.profit : C.loss;
        const [y0, y1] = up ? [box.y - 4, Number(zero)] : [Number(zero), box.y + box.h + 4];
        return (
            `<defs><linearGradient id="fade-${side}" gradientUnits="userSpaceOnUse" x1="0" y1="${up ? y0 : y1}" x2="0" y2="${up ? y1 : y0}"><stop offset="0" stop-color="${color}" stop-opacity="0.45"/><stop offset="1" stop-color="${color}" stop-opacity="0.04"/></linearGradient>` +
            `<clipPath id="clip-${side}"><rect x="${box.x - 4}" y="${y0}" width="${box.w + 8}" height="${Math.max(0, y1 - y0)}"/></clipPath></defs>` +
            `<path d="${area}" fill="url(#fade-${side})" clip-path="url(#clip-${side})"/>` +
            `<path d="${line}" fill="none" stroke="${color}" stroke-width="2.5" stroke-linejoin="round" clip-path="url(#clip-${side})"/>`
        );
    });
    return [
        `<line x1="${box.x}" y1="${zero}" x2="${box.x + box.w}" y2="${zero}" stroke="${C.line}" stroke-dasharray="4 4"/>`,
        ...halves,
        hi > 0 ? text(ax, box.y + 5, money(hi), { size: 12, fill: C.muted }) : '',
        text(ax, Number(zero) + 4, '0.00', { size: 12, fill: C.muted }),
        lo < 0 ? text(ax, box.y + box.h + 4, `−${money(-lo)}`, { size: 12, fill: C.muted }) : '',
        text(box.x, box.y + box.h + 26, dayLabel(x0), { size: 12, fill: C.muted }),
        text(box.x + box.w, box.y + box.h + 26, dayLabel(x1), { size: 12, fill: C.muted, anchor: 'end' }),
    ].join('');
}

export interface SummaryInput {
    /** The account as the journal names it (`The5er · 26969858`). */
    account: string;
    currency: string;
    trades: readonly JournalTrade[];
    balance: number;
    equity: number;
    /** The open positions' result and count. */
    floating: number;
    positions: number;
    now?: number;
}

/** The net P&L card: the account's result and its curve, then today, the open positions, balance and equity. */
export function summaryCard(input: SummaryInput): Card {
    const { trades } = input;
    const s = journalStats(trades);
    const first = trades[trades.length - 1];
    const last = trades[0];
    const today = dailySummary(trades).get(dayKey(input.now ?? Date.now()));
    const range = first && last ? `${dayLabel(first.closedAt)} → ${dayLabel(last.closedAt)}` : 'No closed trades yet';
    const cell = (i: number, name: string, value: string, sub: string, fill = C.bright): string => {
        const x = PAD + i * 220;
        return label(x, 318, name) + text(x, 352, value, { size: 24, weight: 600, fill }) + text(x, 376, sub, { size: 13, fill: C.muted });
    };
    const body = [
        bigMoney(PAD, 140, s.net, 64),
        text(PAD, 178, range, { size: 14, fill: C.muted }),
        text(PAD, 200, `${s.trades} trades (${s.wins}W / ${s.losses}L) · ${signedMoney(s.expectancy ?? 0)} per trade`, { size: 14, fill: C.muted }),
        curve(equityCurve(trades), { x: 430, y: 84, w: 400, h: 150 }),
        `<line x1="${PAD}" y1="282" x2="${W - PAD}" y2="282" stroke="${C.line}"/>`,
        cell(0, 'Today', signedMoney(today?.net ?? 0), `${today?.trades ?? 0} closed`, toneOf(today?.net ?? 0)),
        cell(1, 'Open', signedMoney(input.floating), `${input.positions} position${input.positions === 1 ? '' : 's'}`, toneOf(input.floating)),
        cell(2, 'Balance', money(input.balance), input.currency),
        cell(3, 'Equity', money(input.equity), input.currency),
    ].join('');
    return frame(450, 'Net P&L', input.account, body);
}

/** The performance card: the journal's figures as tiles. */
export function statsCard(account: string, trades: readonly JournalTrade[]): Card {
    const s = journalStats(trades);
    const days = [...dailySummary(trades).values()];
    const green = days.filter((d) => d.net > 0).length;
    const streak = s.streak > 0 ? `${s.streak}W` : s.streak < 0 ? `${-s.streak}L` : '—';
    const tiles: Array<[string, string, string, string?, number?]> = [
        ['Win rate', pct(s.winRate), `${s.wins} wins · ${s.losses} losses`, C.bright, s.winRate ?? 0],
        ['Profit factor', fixed(s.profitFactor), 'gross win ÷ gross loss'],
        ['Avg win / loss', s.avgWin !== null && s.avgLoss ? fixed(s.avgWin / -s.avgLoss) : '—', `${money(s.avgWin ?? 0)} / ${money(-(s.avgLoss ?? 0))}`],
        ['Expectancy', s.expectancy === null ? '—' : signedMoney(s.expectancy), 'net per trade', toneOf(s.expectancy ?? 0)],
        ['Avg R', fixed(s.avgR, 'R'), 'trades with a stop', toneOf(s.avgR ?? 0)],
        ['Max drawdown', s.maxDrawdown ? `−${money(s.maxDrawdown)}` : money(0), 'from an equity peak', s.maxDrawdown ? C.loss : C.bright],
        ['Day win %', pct(s.dayWinRate), `${green} green · ${days.length - green} red days`, C.bright, s.dayWinRate ?? 0],
        ['Streak', streak, `best ${s.longestWinStreak}W · worst ${s.longestLossStreak}L`, toneOf(s.streak)],
    ];
    const tw = (W - 2 * PAD - 3 * 14) / 4;
    const body = tiles
        .map(([name, value, sub, fill = C.bright, share], i) => {
            const x = PAD + (i % 4) * (tw + 14);
            const y = 84 + Math.floor(i / 4) * 132;
            return [
                `<rect x="${x}" y="${y}" width="${tw}" height="118" rx="12" fill="${C.tile}" stroke="${C.line}"/>`,
                label(x + 18, y + 32, name),
                text(x + 18, y + 72, value, { size: 28, weight: 600, fill }),
                share === undefined ? '' : meter(x + 18, y + 84, tw - 36, share),
                text(x + 18, y + 104, sub, { size: 12, fill: C.muted }),
            ].join('');
        })
        .join('');
    return frame(430, 'Performance', `${account} · ${s.trades} trades`, body);
}

export interface ListRow {
    main: string;
    sub: string;
    /** The amount at the right, toned by its sign; omitted for none. */
    value?: number;
}

/** A card of rows: trades, positions, alerts. */
export function listCard(title: string, note: string, rows: readonly ListRow[], empty: string): Card {
    const top = 92;
    const h = 62;
    const body = rows.length
        ? rows
              .map((r, i) => {
                  const y = top + i * h;
                  return [
                      i ? `<line x1="${PAD}" y1="${y - 14}" x2="${W - PAD}" y2="${y - 14}" stroke="${C.line}"/>` : '',
                      text(PAD, y + 8, r.main, { size: 17, weight: 600, fill: C.bright }),
                      text(PAD, y + 30, r.sub, { size: 13, fill: C.muted }),
                      r.value === undefined ? '' : text(W - PAD, y + 20, signedMoney(r.value), { size: 18, weight: 600, fill: toneOf(r.value), anchor: 'end' }),
                  ].join('');
              })
              .join('')
        : text(PAD, top + 20, empty, { size: 15, fill: C.muted });
    return frame(top + Math.max(1, rows.length) * h + 50, title, note, body);
}

/** The latest closed trades as rows. */
export function tradeRows(trades: readonly JournalTrade[], count = 8): ListRow[] {
    return trades.slice(0, count).map((t) => ({
        main: `${t.symbol} · ${t.direction}`,
        sub: `${dayLabel(t.closedAt)} · ${clock(t.openedAt)} → ${clock(t.closedAt)} · ${t.volume} lots${t.r === null ? '' : ` · ${fixed(t.r, 'R')}`}`,
        value: t.net,
    }));
}

/** The month card: each trading day's net P&L in a Monday-first grid, with the month's total. `month` is `YYYY-MM`. */
export function calendarCard(account: string, month: string, trades: readonly JournalTrade[]): Card {
    const [y, m] = month.split('-').map(Number) as [number, number];
    const days = dailySummary(trades.filter((t) => dayKey(t.closedAt).startsWith(month)));
    const net = [...days.values()].reduce((s, d) => s + d.net, 0);
    const lead = (new Date(y, m - 1, 1).getDay() + 6) % 7;
    const count = new Date(y, m, 0).getDate();
    const rows = Math.ceil((lead + count) / 7);
    const cw = (W - 2 * PAD - 6 * 8) / 7;
    const ch = 78;
    const top = 136;
    const head = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].map((d, i) => text(PAD + i * (cw + 8) + 12, top - 12, d, { size: 12, weight: 600, fill: C.muted })).join('');
    const cells: string[] = [];
    for (let d = 1; d <= count; d++) {
        const i = lead + d - 1;
        const x = PAD + (i % 7) * (cw + 8);
        const yy = top + Math.floor(i / 7) * (ch + 8);
        const key = `${month}-${String(d).padStart(2, '0')}`;
        const day = days.get(key);
        const fill = day ? toneOf(day.net) : C.tile;
        cells.push(
            `<rect x="${x}" y="${yy}" width="${cw}" height="${ch}" rx="10" fill="${fill}" fill-opacity="${day ? 0.16 : 1}" stroke="${day ? fill : C.line}" stroke-opacity="${day ? 0.5 : 1}"/>`,
            text(x + 12, yy + 22, String(d), { size: 13, weight: 600, fill: day ? C.bright : C.muted }),
            day ? text(x + 12, yy + 48, signedMoney(day.net), { size: 15, weight: 600, fill: toneOf(day.net) }) : '',
            day ? text(x + 12, yy + 67, `${day.trades} trade${day.trades === 1 ? '' : 's'}`, { size: 11.5, fill: C.muted }) : '',
        );
    }
    const title = new Date(y, m - 1, 15).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
    const summary = text(PAD, 92, `${title} · ${signedMoney(net)} · ${days.size} trading day${days.size === 1 ? '' : 's'}`, { size: 15, weight: 600, fill: toneOf(net) });
    return frame(top + rows * (ch + 8) + 56, 'Calendar', account, summary + head + cells.join(''));
}

/** The card as a PNG, drawn at `scale` times its size so it stays sharp when a phone zooms it. */
export async function cardPng(card: Card, scale = 2): Promise<Blob> {
    const url = URL.createObjectURL(new Blob([card.svg], { type: 'image/svg+xml' }));
    try {
        const img = new Image();
        img.src = url;
        await img.decode();
        const canvas = document.createElement('canvas');
        canvas.width = card.width * scale;
        canvas.height = card.height * scale;
        canvas.getContext('2d')!.drawImage(img, 0, 0, canvas.width, canvas.height);
        return await new Promise((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('The card could not be drawn.'))), 'image/png'));
    } finally {
        URL.revokeObjectURL(url);
    }
}
