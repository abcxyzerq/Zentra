// The Backtest panel's Compare tab: the strategies of one run side by side, each in the color of
// its slot. Built from each strategy's best run per market.
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { curveDrawdown, exitMix, splitTrades, sumCurves, type SideFigures } from '../algo/compare';
import { cutOf, keepRatio, type OverfitRules } from '../algo/oos';
import type { RunFigures } from '../algo/sweep';
import { el } from '../lib/dom';
import type { ChartTooltip } from './backtest-charts';

export interface CompareMarket {
    /** Symbol and timeframe, as shown. */
    label: string;
    net: number;
    trades: number;
    profitFactor: number | null;
    /** Its own drawdown over its high (0 to 1). */
    drawdownPct: number;
    /** Equity over the start by time. */
    equity: ReadonlyArray<{ x: number; y: number }>;
    closed: ReadonlyArray<{ openedAt: number; net: number }>;
    exits: readonly string[];
}

export interface CompareEntry {
    id: string;
    name: string;
    /** Color slot, 0 to 5. */
    slot: number;
    capital: number;
    markets: CompareMarket[];
}

export interface CompareOptions {
    /** The out-of-sample split time, or null without the check. */
    split: number | null;
    spans: { is: number; oos: number } | null;
    rules: OverfitRules;
}

type Verdict = 'holds' | 'fades' | 'overfit' | 'few';
const VERDICT: Record<Verdict, string> = { holds: 'Holds up', fades: 'Fades', overfit: 'Overfit', few: 'Too few trades' };

interface Summary {
    entry: CompareEntry;
    color: string;
    dashed: boolean;
    base: number;
    netPct: number;
    ddPct: number;
    pf: number | null;
    trades: number;
    curve: Array<{ x: number; y: number }>;
    isPct: number | null;
    oosPct: number | null;
    verdict: Verdict | null;
}

const CURVE_STEPS = 320;

export const slotColor = (slot: number): string => `var(--zb-s${slot})`;
const fmtPct = (v: number, digits = 1): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(digits)}%`;
const fmtPf = (v: number | null): string => (v === null ? '—' : Number.isFinite(v) ? v.toFixed(2) : '∞');
const tone = (v: number): string => (v > 0 ? 'zj-profit' : v < 0 ? 'zj-loss' : '');
const shortDate = (t: number): string => new Date(t).toLocaleDateString('en-US', { day: 'numeric', month: 'short', year: '2-digit' });
const pfOf = (s: SideFigures): number | null => (s.grossLoss > 0 ? s.grossWin / s.grossLoss : s.grossWin > 0 ? Infinity : null);
const figuresOfSide = (s: SideFigures): RunFigures => ({ net: s.net, trades: s.trades, profitFactor: pfOf(s), winRate: null, maxDrawdown: 0 });

function summarize(entry: CompareEntry, opts: CompareOptions): Summary {
    const m = Math.max(1, entry.markets.length);
    const base = entry.capital * m;
    const net = entry.markets.reduce((n, x) => n + x.net, 0);
    const curve = sumCurves(
        entry.markets.map((x) => x.equity),
        CURVE_STEPS,
    );
    const all = entry.markets.flatMap((x) => x.closed);
    const total = splitTrades(all, Infinity).is;
    let isPct: number | null = null;
    let oosPct: number | null = null;
    let verdict: Verdict | null = null;
    if (opts.split !== null && opts.spans) {
        const sides = splitTrades(all, opts.split);
        isPct = (sides.is.net / base) * 100;
        oosPct = (sides.oos.net / base) * 100;
        const split = { is: figuresOfSide(sides.is), oos: figuresOfSide(sides.oos) };
        // The rules count trades for one market: the strategy's markets together need that many each.
        const cut = cutOf(split, keepRatio(split, opts.spans.is, opts.spans.oos), { ...opts.rules, minTrades: opts.rules.minTrades * m });
        verdict = cut === null ? 'holds' : cut === 'few' ? 'few' : cut === 'fades' ? 'fades' : 'overfit';
    }
    return {
        entry,
        color: slotColor(entry.slot),
        dashed: entry.slot >= 3,
        base,
        netPct: (net / base) * 100,
        ddPct: curveDrawdown(curve, base) * 100,
        pf: pfOf(total),
        trades: total.trades,
        curve,
        isPct,
        oosPct,
        verdict,
    };
}

export const COMPARE_STYLE = `
.zb { --zb-s0:#257de0; --zb-s1:#f47230; --zb-s2:#8a5cc7; --zb-s3:#008a17; --zb-s4:#0e8fa6; --zb-s5:#f2a600; }
:root:not([data-vd-shade='light']):not([data-vd-shade='tint']) .zb { --zb-s0:#338ced; --zb-s1:#e76624; --zb-s2:#9887ef; --zb-s3:#0aac23; --zb-s4:#22a9c2; --zb-s5:#d28e05; }
.zc-lead { font-size:13px; line-height:1.55; color:var(--vela-fg); margin:0; }
.zc-lead b { color:var(--vela-fg-bright); font-weight:600; }
.zc-dot { flex:none; width:8px; height:8px; border-radius:50%; display:inline-block; }
.zc-tiles { display:grid; grid-template-columns:repeat(auto-fill, minmax(190px, 1fr)); gap:10px; }
.zc-tile { all:unset; box-sizing:border-box; display:flex; flex-direction:column; gap:6px; padding:12px 14px; border-radius:10px; background:var(--vela-surface-sunken); cursor:pointer; min-width:0; border-top:3px solid var(--zc-c); }
.zc-tile:hover { background:color-mix(in srgb, var(--zc-c) 7%, var(--vela-surface-sunken)); }
.zc-tile:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zc-tile-name { display:flex; align-items:center; gap:6px; font-size:12px; font-weight:600; color:var(--vela-fg-bright); min-width:0; }
.zc-tile-name > span:last-child { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zc-tile-v { font-size:24px; font-weight:600; line-height:1.1; }
.zc-tile-sub { font-size:11px; color:var(--vela-fg-muted); }
.zc-strip { display:grid; grid-template-columns:28px 1fr 52px; align-items:center; gap:2px 6px; font-size:10.5px; color:var(--vela-fg-muted); }
.zc-strip-track { position:relative; height:6px; border-radius:3px; background:color-mix(in srgb, var(--vela-fg) 7%, transparent); }
.zc-strip-bar { position:absolute; top:0; bottom:0; border-radius:3px; background:var(--zc-c); }
.zc-strip-bar.zc-oos { background:repeating-linear-gradient(135deg, var(--zc-c) 0 3px, color-mix(in srgb, var(--zc-c) 45%, transparent) 3px 5px); }
.zc-strip b { text-align:right; font-weight:600; color:var(--vela-fg-bright); }
.zc-badge { align-self:flex-start; font-size:10.5px; font-weight:600; padding:1px 7px; border-radius:999px; }
.zc-badge[data-v=holds] { background:color-mix(in srgb, var(--zj-profit) 18%, transparent); color:var(--zj-profit); }
.zc-badge[data-v=fades], .zc-badge[data-v=few] { background:color-mix(in srgb, var(--vela-warning, #e5a00d) 18%, transparent); color:var(--vela-warning, #c98500); }
.zc-badge[data-v=overfit] { background:color-mix(in srgb, var(--zj-loss) 18%, transparent); color:var(--zj-loss); }
.zc-plot { position:relative; height:230px; margin:4px 0 18px 40px; }
.zc-plot svg { position:absolute; inset:0; width:100%; height:100%; overflow:visible; }
.zc-plot path { vector-effect:non-scaling-stroke; }
.zc-ytick { position:absolute; left:-40px; width:34px; text-align:right; font-size:10px; color:var(--vela-fg-muted); transform:translateY(-50%); }
.zc-xtick { position:absolute; top:100%; margin-top:4px; font-size:10px; color:var(--vela-fg-muted); transform:translateX(-50%); white-space:nowrap; }
.zc-xtick:first-of-type { transform:none; }
.zc-oos-tag { position:absolute; top:2px; font-size:10px; font-weight:600; letter-spacing:.06em; color:var(--vela-fg-muted); padding-left:6px; }
.zc-cross { position:absolute; top:0; bottom:0; width:0; border-left:1px solid var(--vela-border-strong); pointer-events:none; }
.zc-cross[hidden] { display:none; }
.zc-hit { position:absolute; inset:0; cursor:crosshair; }
.zc-legend { display:flex; flex-wrap:wrap; gap:4px 14px; font-size:11.5px; color:var(--vela-fg-muted); }
.zc-legend > span { display:inline-flex; align-items:center; gap:6px; }
.zc-legend i { width:16px; height:0; border-top:2px solid var(--zc-c); }
.zc-legend i.zc-dash { border-top-style:dashed; }
.zc-legend i.zc-hatch { width:10px; height:10px; border:0; border-radius:2px; background:repeating-linear-gradient(135deg, var(--vela-fg-muted) 0 3px, transparent 3px 5px); }
.zc-legend i.zc-solid { width:10px; height:10px; border:0; border-radius:2px; background:var(--vela-fg-muted); }
.zc-bars { position:relative; display:flex; align-items:stretch; gap:14px; height:150px; margin:0 0 24px 40px; }
.zc-zero { position:absolute; left:0; right:0; border-top:1px solid var(--vela-border-strong); pointer-events:none; }
.zc-group { position:relative; flex:1; display:flex; gap:2px; min-width:0; }
.zc-col { position:relative; flex:1; min-width:3px; max-width:26px; }
.zc-bar { position:absolute; left:0; right:0; background:var(--zc-c); }
.zc-bar[data-up='true'] { border-radius:4px 4px 0 0; }
.zc-bar[data-up='false'] { border-radius:0 0 4px 4px; }
.zc-bar.zc-oos { background:repeating-linear-gradient(135deg, var(--zc-c) 0 3px, color-mix(in srgb, var(--zc-c) 45%, transparent) 3px 5px); }
.zc-col:hover .zc-bar { filter:brightness(1.12); }
.zc-glabel { position:absolute; top:100%; left:0; right:0; margin-top:5px; text-align:center; font-size:10.5px; color:var(--vela-fg-muted); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zc-mix { display:grid; grid-template-columns:minmax(80px, 140px) 1fr; align-items:center; gap:8px 10px; font-size:11.5px; }
.zc-mix-name { display:flex; align-items:center; gap:6px; min-width:0; color:var(--vela-fg-bright); }
.zc-mix-name span:last-child { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zc-mix-bar { display:flex; gap:2px; height:14px; }
.zc-mix-seg { min-width:2px; border-radius:2px; }
.zc-heat td[data-heat] { font-weight:500; }
.zc-heat th.zc-strat { text-align:right; }
.zc-heat th.zc-strat > span { display:inline-flex; align-items:center; gap:5px; }
`;

const MIX_SHADES = [72, 52, 36, 22, 12];

function badgeOf(v: Verdict): HTMLElement {
    const b = el('span', 'zc-badge', VERDICT[v]);
    b.dataset.v = v;
    return b;
}

function niceTicks(lo: number, hi: number, count = 4): number[] {
    const span = hi - lo || 1;
    const raw = span / count;
    const mag = 10 ** Math.floor(Math.log10(raw));
    const n = raw / mag;
    const step = (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * mag;
    const out: number[] = [];
    for (let v = Math.ceil(lo / step) * step; v <= hi + 1e-9; v += step) out.push(Number(v.toPrecision(10)));
    return out;
}

export interface ComparePage {
    el: HTMLElement;
    update(entries: readonly CompareEntry[], opts: CompareOptions): void;
    destroy(): void;
}

export function createComparePage(tip: ChartTooltip, onFocus: (id: string) => void): ComparePage {
    let sums: Summary[] = [];
    let opts: CompareOptions | null = null;
    let eqMode: 'pct' | 'dd' = 'pct';
    let heatMetric: 'net' | 'pf' | 'dd' = 'net';

    const lead = el('p', 'zc-lead');
    const tiles = el('div', 'zc-tiles');
    const plot = el('div', 'zc-plot');
    const eqLegend = el('div', 'zc-legend');
    const marketBars = el('div', 'zc-bars');
    const splitBars = el('div', 'zc-bars');
    const splitLegend = el('div', 'zc-legend');
    const mix = el('div', 'zc-mix');
    const mixLegend = el('div', 'zc-legend');
    const heatWrap = el('div', 'zb-table-wrap');

    const eqToggle = createToggleGroup({
        items: [
            { value: 'pct', label: 'Net %' },
            { value: 'dd', label: 'Drawdown' },
        ],
        defaultValue: 'pct',
        size: 'sm',
        label: 'Equity view',
        onValueChange: (v) => {
            if (v !== 'pct' && v !== 'dd') return;
            eqMode = v;
            renderEquity();
        },
    });
    const heatToggle = createToggleGroup({
        items: [
            { value: 'net', label: 'Net %' },
            { value: 'pf', label: 'PF' },
            { value: 'dd', label: 'Max DD' },
        ],
        defaultValue: 'net',
        size: 'sm',
        label: 'Heat table metric',
        onValueChange: (v) => {
            if (v !== 'net' && v !== 'pf' && v !== 'dd') return;
            heatMetric = v;
            renderHeat();
        },
    });

    const head = (title: string, ...right: Node[]) => el('div', 'zb-card-head', el('span', 'zb-card-title', title), ...right);
    const card = (...children: Node[]) => el('div', 'zj-card', ...children);
    const splitCard = card(head('In-sample vs out-of-sample'), splitBars, splitLegend);
    const root = el(
        'div',
        'zb-page',
        lead,
        tiles,
        card(head('Equity, all markets', eqToggle.el), plot, eqLegend),
        el('div', 'zb-grid-2', card(head('Net by market'), marketBars), splitCard),
        card(head('How trades end'), mix, mixLegend),
        card(head('Market × strategy', heatToggle.el), heatWrap),
    );

    const renderLead = () => {
        if (!sums.length) return lead.replaceChildren();
        const markets = sums[0]!.entry.markets.length;
        const best = [...sums].sort((a, b) => b.netPct - a.netPct)[0]!;
        const parts: Array<Node | string> = [
            `Across ${markets} ${markets === 1 ? 'market' : 'markets'}, `,
            el('b', '', best.entry.name),
            ` made ${fmtPct(best.netPct)} with a worst drawdown of ${best.ddPct.toFixed(1)}%.`,
        ];
        const checked = sums.filter((s) => s.oosPct !== null);
        if (checked.length && opts?.spans) {
            const held = [...checked].sort((a, b) => b.oosPct! - a.oosPct!)[0]!;
            const months = Math.round(opts.spans.oos / (30.44 * 86_400_000));
            parts.push(` Out of sample, `, el('b', '', held.entry.name), ` did best (${fmtPct(held.oosPct!)} in the last ${months} ${months === 1 ? 'month' : 'months'}).`);
        }
        lead.replaceChildren(...parts);
    };

    const renderTiles = () => {
        const maxAbs = Math.max(1e-9, ...sums.flatMap((s) => [Math.abs(s.isPct ?? 0), Math.abs(s.oosPct ?? 0)]));
        const strip = (label: string, v: number, oos: boolean) => {
            const w = (Math.abs(v) / maxAbs) * 50;
            const bar = el('i', `zc-strip-bar${oos ? ' zc-oos' : ''}`);
            bar.style.left = `${v >= 0 ? 50 : 50 - w}%`;
            bar.style.width = `${w}%`;
            return [el('span', '', label), el('span', 'zc-strip-track', bar), el('b', tone(v), fmtPct(v))];
        };
        tiles.replaceChildren(
            ...sums.map((s) => {
                const dot = el('i', 'zc-dot');
                dot.style.background = s.color;
                const t = el(
                    'button',
                    { type: 'button', className: 'zc-tile', title: 'Show this strategy’s runs' },
                    el('span', 'zc-tile-name', dot, el('span', '', s.entry.name)),
                    el('span', `zc-tile-v ${tone(s.netPct)}`, fmtPct(s.netPct)),
                    el('span', 'zc-tile-sub', `PF ${fmtPf(s.pf)} · DD ${s.ddPct.toFixed(1)}% · ${s.trades.toLocaleString('en-US')} trades`),
                    ...(s.isPct !== null && s.oosPct !== null ? [el('span', 'zc-strip', ...strip('IS', s.isPct, false), ...strip('OOS', s.oosPct, true))] : []),
                    ...(s.verdict ? [badgeOf(s.verdict)] : []),
                );
                t.style.setProperty('--zc-c', s.color);
                t.addEventListener('click', () => onFocus(s.entry.id));
                return t;
            }),
        );
    };

    const seriesOf = (s: Summary): number[] => {
        const pct = s.curve.map((p) => (p.y / s.base) * 100);
        if (eqMode === 'pct') return pct;
        let high = 0;
        return s.curve.map((p) => {
            high = Math.max(high, p.y);
            return -((high - p.y) / (s.base + high)) * 100;
        });
    };

    const renderEquity = () => {
        tip.hide();
        const series = sums.map((s) => ({ s, ys: seriesOf(s) }));
        const xs = sums.flatMap((s) => (s.curve.length ? [s.curve[0]!.x, s.curve[s.curve.length - 1]!.x] : []));
        if (!xs.length) return plot.replaceChildren();
        const x0 = Math.min(...xs);
        const x1 = Math.max(...xs);
        const all = series.flatMap((r) => r.ys);
        const lo = Math.min(0, ...all);
        const hi = Math.max(0, ...all);
        const pad = (hi - lo || 1) * 0.06;
        const y0 = lo - (lo < 0 ? pad : 0);
        const y1 = hi + pad;
        const fx = (x: number) => (x1 > x0 ? ((x - x0) / (x1 - x0)) * 1000 : 0);
        const fy = (y: number) => ((y1 - y) / (y1 - y0)) * 1000;
        const ns = 'http://www.w3.org/2000/svg';
        const svg = document.createElementNS(ns, 'svg');
        svg.setAttribute('viewBox', '0 0 1000 1000');
        svg.setAttribute('preserveAspectRatio', 'none');
        const add = (tag: string, at: Record<string, string>) => {
            const n = document.createElementNS(ns, tag);
            for (const [k, v] of Object.entries(at)) n.setAttribute(k, v);
            svg.append(n);
            return n;
        };
        const nodes: HTMLElement[] = [];
        const split = opts?.split ?? null;
        if (split !== null && split > x0 && split < x1) {
            add('rect', { x: String(fx(split)), y: '0', width: String(1000 - fx(split)), height: '1000', fill: 'color-mix(in srgb, var(--vela-fg) 5%, transparent)' });
            add('path', { d: `M${fx(split)} 0V1000`, stroke: 'var(--vela-border-strong)', 'stroke-dasharray': '4 3', fill: 'none' });
            const tag = el('span', 'zc-oos-tag', 'OUT OF SAMPLE');
            tag.style.left = `${fx(split) / 10}%`;
            nodes.push(tag);
        }
        for (const t of niceTicks(lo, hi)) {
            add('path', { d: `M0 ${fy(t)}H1000`, stroke: t === 0 ? 'var(--vela-border-strong)' : 'var(--vela-border)', fill: 'none', 'stroke-width': '1' });
            const lab = el('span', 'zc-ytick', `${t > 0 ? '+' : t < 0 ? '−' : ''}${Math.abs(t)}%`);
            lab.style.top = `${fy(t) / 10}%`;
            nodes.push(lab);
        }
        for (const { s, ys } of series) {
            if (!ys.length) continue;
            const d = ys.map((y, i) => `${i ? 'L' : 'M'}${fx(s.curve[i]!.x).toFixed(1)} ${fy(y).toFixed(1)}`).join('');
            add('path', { d, stroke: s.color, 'stroke-width': '2', fill: 'none', 'stroke-linejoin': 'round', ...(s.dashed ? { 'stroke-dasharray': '6 3' } : {}) });
        }
        const ticks = [x0, ...(split !== null && split > x0 && split < x1 ? [split] : []), x1];
        for (const t of ticks) {
            const lab = el('span', 'zc-xtick', shortDate(t));
            lab.style.left = `${fx(t) / 10}%`;
            if (t === x1) lab.style.transform = 'translateX(-100%)';
            nodes.push(lab);
        }
        const cross = el('div', 'zc-cross');
        cross.hidden = true;
        const hit = el('div', 'zc-hit');
        hit.addEventListener('pointermove', (e) => {
            const r = hit.getBoundingClientRect();
            const frac = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
            const t = x0 + frac * (x1 - x0);
            cross.hidden = false;
            cross.style.left = `${frac * 100}%`;
            const rows = series
                .map(({ s, ys }) => {
                    let k = 0;
                    while (k + 1 < s.curve.length && s.curve[k + 1]!.x <= t) k += 1;
                    return { s, v: ys[k] ?? 0 };
                })
                .sort((a, b) => b.v - a.v);
            tip.show(e, [
                { text: shortDate(t), tone: 'muted' },
                ...rows.map((r) => ({ text: `${r.s.entry.name}  ${fmtPct(r.v, 2)}`, tone: (r.v >= 0 ? 'profit' : 'loss') as 'profit' | 'loss' })),
                ...(split !== null && t >= split ? [{ text: 'Out of sample', tone: 'muted' as const }] : []),
            ]);
        });
        hit.addEventListener('pointerleave', () => {
            cross.hidden = true;
            tip.hide();
        });
        plot.replaceChildren(svg, ...nodes, cross, hit);
        eqLegend.replaceChildren(
            ...sums.map((s) => {
                const i = el('i', s.dashed ? 'zc-dash' : '');
                const item = el('span', '', i, s.entry.name);
                item.style.setProperty('--zc-c', s.color);
                return item;
            }),
        );
    };

    /** Grouped bars around a zero line: `groups[g].bars[b]` with a color and an optional hatch. */
    const drawBars = (
        box: HTMLElement,
        groups: Array<{ label: string; bars: Array<{ value: number; color: string; oos?: boolean; tip: Array<{ text: string; tone?: 'profit' | 'loss' | 'muted' }> }> }>,
    ) => {
        const vals = groups.flatMap((g) => g.bars.map((b) => b.value));
        const lo = Math.min(0, ...vals);
        const hi = Math.max(0, ...vals);
        const span = hi - lo || 1;
        const zero = (hi / span) * 100;
        const zeroLine = el('div', 'zc-zero');
        zeroLine.style.top = `${zero}%`;
        const ticks = niceTicks(lo, hi, 3).map((t) => {
            const lab = el('span', 'zc-ytick', `${t > 0 ? '+' : t < 0 ? '−' : ''}${Math.abs(t)}%`);
            lab.style.top = `${((hi - t) / span) * 100}%`;
            return lab;
        });
        box.replaceChildren(
            ...ticks,
            zeroLine,
            ...groups.map((g) =>
                el(
                    'div',
                    'zc-group',
                    ...g.bars.map((b) => {
                        const bar = el('i', `zc-bar${b.oos ? ' zc-oos' : ''}`);
                        const h = (Math.abs(b.value) / span) * 100;
                        bar.dataset.up = String(b.value >= 0);
                        bar.style.top = `${b.value >= 0 ? zero - h : zero}%`;
                        bar.style.height = `${Math.max(h, 0.6)}%`;
                        const col = el('div', 'zc-col', bar);
                        col.style.setProperty('--zc-c', b.color);
                        col.addEventListener('pointermove', (e) => tip.show(e, b.tip));
                        col.addEventListener('pointerleave', () => tip.hide());
                        return col;
                    }),
                    el('span', 'zc-glabel', g.label),
                ),
            ),
        );
    };

    const renderMarkets = () => {
        const labels = [...new Set(sums.flatMap((s) => s.entry.markets.map((m) => m.label)))];
        drawBars(
            marketBars,
            labels.map((label) => ({
                label,
                bars: sums.flatMap((s) => {
                    const m = s.entry.markets.find((x) => x.label === label);
                    if (!m) return [];
                    const v = (m.net / s.entry.capital) * 100;
                    return [
                        {
                            value: v,
                            color: s.color,
                            tip: [
                                { text: `${s.entry.name} · ${label}` },
                                { text: fmtPct(v, 2), tone: v >= 0 ? ('profit' as const) : ('loss' as const) },
                                { text: `PF ${fmtPf(m.profitFactor)} · DD ${(m.drawdownPct * 100).toFixed(1)}% · ${m.trades} trades`, tone: 'muted' as const },
                            ],
                        },
                    ];
                }),
            })),
        );
    };

    const renderSplit = () => {
        const checked = sums.filter((s) => s.isPct !== null && s.oosPct !== null);
        splitCard.hidden = !checked.length;
        if (!checked.length) return;
        drawBars(
            splitBars,
            checked.map((s) => ({
                label: s.entry.name,
                bars: [
                    { value: s.isPct!, color: s.color, tip: [{ text: `${s.entry.name} · in sample` }, { text: fmtPct(s.isPct!, 2), tone: s.isPct! >= 0 ? 'profit' : 'loss' }] },
                    { value: s.oosPct!, color: s.color, oos: true, tip: [{ text: `${s.entry.name} · out of sample` }, { text: fmtPct(s.oosPct!, 2), tone: s.oosPct! >= 0 ? 'profit' : 'loss' }] },
                ],
            })),
        );
        splitLegend.replaceChildren(el('span', '', el('i', 'zc-solid'), 'In sample'), el('span', '', el('i', 'zc-hatch'), 'Out of sample'));
    };

    const renderMix = () => {
        const global = exitMix(sums.flatMap((s) => s.entry.markets.flatMap((m) => m.exits)));
        const known = new Set(global.filter((g) => g.reason !== 'Other').map((g) => g.reason));
        const shade = (i: number) => `color-mix(in srgb, var(--vela-fg) ${MIX_SHADES[Math.min(i, MIX_SHADES.length - 1)]}%, transparent)`;
        mix.replaceChildren(
            ...sums.flatMap((s) => {
                const counts = new Map<string, number>();
                for (const r of s.entry.markets.flatMap((m) => m.exits)) {
                    const key = known.has(r.trim()) ? r.trim() : 'Other';
                    counts.set(key, (counts.get(key) ?? 0) + 1);
                }
                const total = [...counts.values()].reduce((a, b) => a + b, 0) || 1;
                const dot = el('i', 'zc-dot');
                dot.style.background = s.color;
                return [
                    el('span', 'zc-mix-name', dot, el('span', '', s.entry.name)),
                    el(
                        'div',
                        'zc-mix-bar',
                        ...global.flatMap((g, i) => {
                            const n = counts.get(g.reason) ?? 0;
                            if (!n) return [];
                            const seg = el('i', 'zc-mix-seg');
                            seg.style.flex = String(n);
                            seg.style.background = shade(i);
                            seg.addEventListener('pointermove', (e) => tip.show(e, [{ text: `${s.entry.name} · ${g.reason}` }, { text: `${n} trades · ${((n / total) * 100).toFixed(0)}%`, tone: 'muted' }]));
                            seg.addEventListener('pointerleave', () => tip.hide());
                            return [seg];
                        }),
                    ),
                ];
            }),
        );
        mixLegend.replaceChildren(
            ...global.map((g, i) => {
                const sw = el('i', 'zc-solid');
                sw.style.background = shade(i);
                return el('span', '', sw, g.reason);
            }),
        );
    };

    const renderHeat = () => {
        const labels = [...new Set(sums.flatMap((s) => s.entry.markets.map((m) => m.label)))];
        const value = (s: Summary, m: CompareMarket): number | null =>
            heatMetric === 'net' ? (m.net / s.entry.capital) * 100 : heatMetric === 'pf' ? m.profitFactor : m.drawdownPct * 100;
        const cells = labels.map((label) => sums.map((s) => {
            const m = s.entry.markets.find((x) => x.label === label);
            return m ? value(s, m) : null;
        }));
        const finite = cells.flat().filter((v): v is number => v !== null && Number.isFinite(v));
        // Net and PF are good when high (PF around 1 is neutral); drawdown is only ever bad.
        const score = (v: number) => (heatMetric === 'net' ? v : heatMetric === 'pf' ? v - 1 : -v);
        const maxAbs = Math.max(1e-9, ...finite.map((v) => Math.abs(score(v))));
        const fmt = (v: number) => (heatMetric === 'net' ? fmtPct(v) : heatMetric === 'pf' ? fmtPf(v) : `${v.toFixed(1)}%`);
        heatWrap.replaceChildren(
            el(
                'table',
                'zb-tbl zc-heat',
                el(
                    'thead',
                    '',
                    el(
                        'tr',
                        '',
                        el('th', '', 'Market'),
                        ...sums.map((s) => {
                            const dot = el('i', 'zc-dot');
                            dot.style.background = s.color;
                            return el('th', 'zc-strat', el('span', '', dot, s.entry.name));
                        }),
                    ),
                ),
                el(
                    'tbody',
                    '',
                    ...labels.map((label, r) =>
                        el(
                            'tr',
                            '',
                            el('td', '', label),
                            ...cells[r]!.map((v) => {
                                if (v === null) return el('td', 'zb-m', '—');
                                const sc = Number.isFinite(v) ? score(v) : 1;
                                const td = el('td', sc > 0 ? 'zj-profit' : sc < 0 ? 'zj-loss' : '', fmt(v));
                                const strength = Math.min(1, Math.abs(sc) / maxAbs);
                                td.dataset.heat = '';
                                td.style.background = `color-mix(in srgb, var(${sc >= 0 ? '--zj-profit' : '--zj-loss'}) ${Math.round(4 + strength * 22)}%, transparent)`;
                                return td;
                            }),
                        ),
                    ),
                ),
            ),
        );
    };

    return {
        el: root,
        update(entries, next) {
            opts = next;
            sums = entries.map((e) => summarize(e, next));
            renderLead();
            renderTiles();
            renderEquity();
            renderMarkets();
            renderSplit();
            renderMix();
            renderHeat();
        },
        destroy() {
            tip.hide();
            eqToggle.destroy();
            heatToggle.destroy();
        },
    };
}
