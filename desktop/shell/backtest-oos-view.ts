// The Sweep tab's out-of-sample summary: every combination's in-sample and out-of-sample result,
// why the overfit rules cut the ones they cut, and the rules themselves.
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { checkCombo, SPLIT_STRIDE, SplitStat, summarizeSplit, type Cut, type OverfitRules, type SplitSummary } from '../algo/oos';
import { combinationAt, type SweepAxis } from '../algo/sweep';
import { el } from '../lib/dom';
import type { ChartTooltip } from './backtest-charts';

export interface OosMarket {
    label: string;
    /** The sweep's split figures, {@link SPLIT_STRIDE} numbers per combination. */
    stats: Float64Array;
    axes: SweepAxis[];
}

export interface OosViewData {
    markets: OosMarket[];
    spans: { is: number; oos: number };
    capital: number;
    rules: OverfitRules;
    /** The top-ranked run, and the top-ranked one that holds up, in percent of the capital. */
    best: { isPct: number; oosPct: number } | null;
    bestHolding: { isPct: number; oosPct: number; profitFactor: number | null } | null;
    hideOverfit: boolean;
}

export const cutLabel = (cut: Cut, rules: OverfitRules): string =>
    cut === 'few'
        ? 'Too few trades'
        : cut === 'isLoss'
          ? 'Loses in sample'
          : cut === 'oosLoss'
            ? `OOS PF < ${rules.minOosPF}`
            : cut === 'fades'
              ? `OOS keeps < ${Math.round(rules.minKeep * 100)}%`
              : 'Lone peak';

/** Most dots the scatter draws; a seeded sample of all combinations stands for the rest. */
const MAX_DOTS = 2500;

export const OOS_STYLE = `
.zo:where(:not([hidden])) { display:flex; flex-direction:column; gap:12px; }
.zo-tiles { display:grid; grid-template-columns:repeat(5, minmax(0, 1fr)); gap:10px; }
.zo-tile { min-width:0; padding:10px 12px; border-radius:10px; background:var(--vela-surface-sunken); }
.zo-lbl { font-size:10.5px; font-weight:600; letter-spacing:.07em; text-transform:uppercase; color:var(--vela-fg-muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.zo-val { font-size:20px; font-weight:600; color:var(--vela-fg-bright); margin-top:2px; }
.zo-sub { font-size:11px; color:var(--vela-fg-muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.zo-scatter { position:relative; height:240px; margin:4px 0 20px 40px; }
.zo-scatter svg { position:absolute; inset:0; width:100%; height:100%; overflow:visible; }
.zo-scatter path { vector-effect:non-scaling-stroke; }
.zo-axis { position:absolute; font-size:10px; color:var(--vela-fg-muted); white-space:nowrap; }
.zo-ylab { left:-40px; width:34px; text-align:right; transform:translateY(-50%); }
.zo-xlab { top:100%; margin-top:4px; transform:translateX(-50%); }
.zo-title-x { right:0; top:100%; margin-top:4px; }
.zo-title-y { left:4px; top:2px; }
.zo-hit { position:absolute; inset:0; cursor:crosshair; }
.zo-cuts { display:grid; grid-template-columns:minmax(110px, auto) 1fr 44px; align-items:center; gap:6px 10px; font-size:11.5px; }
.zo-cuts > span:first-child, .zo-cut-name { color:var(--vela-fg); white-space:nowrap; }
.zo-cut-track { height:8px; border-radius:4px; background:color-mix(in srgb, var(--vela-fg) 6%, transparent); overflow:hidden; }
.zo-cut-bar { display:block; height:100%; border-radius:4px; }
.zo-cut-n { text-align:right; color:var(--vela-fg-bright); font-weight:500; }
.zo-cut-name.zo-sub-row { color:var(--vela-fg-muted); padding-left:10px; }
.zo-rules { display:flex; flex-direction:column; gap:6px; margin-top:4px; padding-top:10px; border-top:1px solid var(--vela-border); font-size:11.5px; color:var(--vela-fg-muted); }
.zo-rule { display:flex; align-items:center; justify-content:space-between; gap:8px; }
.zo-rule input { width:64px; }
.zo-head-note { font-size:11px; color:var(--vela-fg-muted); }
@container (max-width: 820px) { .zo-tiles { grid-template-columns:repeat(3, minmax(0, 1fr)); } .zo-tile:nth-child(n+4) .zo-sub { display:none; } }
@container (max-width: 520px) { .zo-tiles { grid-template-columns:repeat(2, minmax(0, 1fr)); } }
`;

function medianOos(markets: readonly OosMarket[]): number | null {
    const all: number[] = [];
    for (const mk of markets) {
        for (let o = 0; o < mk.stats.length; o += SPLIT_STRIDE) if (Number.isFinite(mk.stats[o + SplitStat.isNet]!)) all.push(mk.stats[o + SplitStat.oosNet]!);
    }
    if (!all.length) return null;
    all.sort((a, b) => a - b);
    const mid = all.length >> 1;
    return all.length % 2 ? all[mid]! : (all[mid - 1]! + all[mid]!) / 2;
}

const fmtPct = (v: number): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(1)}%`;
const tone = (v: number): string => (v > 0 ? 'zj-profit' : v < 0 ? 'zj-loss' : '');

export interface OosView {
    el: HTMLElement;
    update(data: OosViewData): void;
    destroy(): void;
}

export function createOosView(tip: ChartTooltip, onRules: (rules: OverfitRules) => void, onHideOverfit: (on: boolean) => void): OosView {
    let data: OosViewData | null = null;
    const tiles = el('div', 'zo-tiles');
    const scatter = el('div', 'zo-scatter');
    const scatterLegend = el('div', 'zc-legend');
    const cuts = el('div', 'zo-cuts');

    const num = (label: string, value: () => number, apply: (v: number) => OverfitRules | null, step: string) => {
        const input = el('input', { type: 'number', step, min: '0', className: 'zb-num', ariaLabel: label });
        input.addEventListener('change', () => {
            if (!data) return;
            const next = apply(Number(input.value));
            if (next) onRules(next);
            else input.value = String(value());
        });
        return { row: el('label', 'zo-rule', el('span', '', label), input), sync: () => (input.value = String(value())) };
    };
    const rules = () => data!.rules;
    const ok = (v: number) => Number.isFinite(v) && v >= 0;
    const fields = [
        num('Trades in sample ≥', () => rules().minTrades, (v) => (ok(v) ? { ...rules(), minTrades: Math.round(v) } : null), '1'),
        num('OOS profit factor ≥', () => rules().minOosPF, (v) => (ok(v) ? { ...rules(), minOosPF: v } : null), '0.1'),
        num('OOS keeps ≥ % of IS pace', () => Math.round(rules().minKeep * 100), (v) => (ok(v) ? { ...rules(), minKeep: v / 100 } : null), '5'),
        num('Lone peak: neighbors < % of IS', () => Math.round(rules().minNeighbor * 100), (v) => (ok(v) ? { ...rules(), minNeighbor: v / 100 } : null), '5'),
    ];
    const peakSwitch = createSwitch({ size: 'sm', label: 'Also cut lone peaks', onCheckedChange: (on) => data && onRules({ ...rules(), cutPeaks: on }) });
    const hideSwitch = createSwitch({ size: 'sm', label: 'Hide overfit runs', onCheckedChange: (on) => onHideOverfit(on) });
    const rulesBox = el('div', 'zo-rules', ...fields.map((f) => f.row), el('label', 'zo-rule', el('span', '', 'Also cut lone peaks'), peakSwitch.el));

    const card = (...children: Node[]) => el('div', 'zj-card', ...children);
    const head = (title: string, ...right: Node[]) => el('div', 'zb-card-head', el('span', 'zb-card-title', title), ...right);
    const root = el(
        'div',
        'zo',
        el('div', 'zb-card-head', el('span', 'zo-head-note', 'Runs rank on the in-sample part only; the held-back part scores them.'), el('label', 'zo-rule', hideSwitch.el, el('span', '', 'Hide overfit'))),
        tiles,
        el('div', 'zb-grid-2', card(head('Each combination: in sample vs out of sample'), scatter, scatterLegend), card(head('Why combinations are cut'), cuts, rulesBox)),
    );

    const tile = (label: string, value: string, sub: string, cls = '') => el('div', 'zo-tile', el('div', 'zo-lbl', label), el('div', `zo-val ${cls}`.trim(), value), el('div', 'zo-sub', sub));

    const renderTiles = (sum: SplitSummary, d: OosViewData) => {
        const medPct = sum.medianOos === null ? null : (sum.medianOos / d.capital) * 100;
        tiles.replaceChildren(
            tile('Combinations', sum.combos.toLocaleString('en-US'), `${sum.holds.toLocaleString('en-US')} hold up`),
            tile('Profitable OOS', sum.combos ? `${Math.round((sum.profitableOos / sum.combos) * 100)}%` : '—', 'of all combinations'),
            tile('Median OOS', medPct === null ? '—' : fmtPct(medPct), 'every combination', medPct === null ? '' : tone(medPct)),
            tile('Best IS → OOS', d.best ? fmtPct(d.best.oosPct) : '—', d.best ? `IS ${fmtPct(d.best.isPct)} · raw pick` : '', d.best ? tone(d.best.oosPct) : ''),
            tile(
                'Best that holds up',
                d.bestHolding ? fmtPct(d.bestHolding.oosPct) : '—',
                d.bestHolding ? `IS ${fmtPct(d.bestHolding.isPct)} · PF ${d.bestHolding.profitFactor === null ? '—' : d.bestHolding.profitFactor.toFixed(2)}` : 'none passes the rules',
                d.bestHolding ? tone(d.bestHolding.oosPct) : '',
            ),
        );
    };

    const renderCuts = (sum: SplitSummary, d: OosViewData) => {
        const order: Cut[] = ['few', 'isLoss', 'oosLoss', 'fades', ...(d.rules.cutPeaks ? (['peak'] as Cut[]) : [])];
        const total = Math.max(1, sum.combos);
        const color: Record<Cut, string> = { few: 'var(--vela-fg-faint)', isLoss: 'var(--vela-fg-faint)', oosLoss: 'var(--zj-loss)', fades: 'var(--vela-warning, #e5a00d)', peak: 'var(--vela-warning, #e5a00d)' };
        const row = (name: string, n: number, bg: string, sub = false) => {
            const bar = el('i', 'zo-cut-bar');
            bar.style.width = `${(n / total) * 100}%`;
            bar.style.background = bg;
            return [el('span', `zo-cut-name${sub ? ' zo-sub-row' : ''}`, name), el('span', 'zo-cut-track', bar), el('span', 'zo-cut-n', n.toLocaleString('en-US'))];
        };
        cuts.replaceChildren(
            ...row('Holds up', sum.holds, 'var(--zj-profit)'),
            ...(sum.flagged ? row('⚠ of which lone peak', sum.flagged, 'color-mix(in srgb, var(--vela-warning, #e5a00d) 45%, transparent)', true) : []),
            ...order.flatMap((c) => row(cutLabel(c, d.rules), sum.cuts[c], color[c])),
        );
        for (const f of fields) f.sync();
        peakSwitch.setChecked(d.rules.cutPeaks);
    };

    const renderScatter = (d: OosViewData) => {
        tip.hide();
        // A seeded reservoir keeps the drawn sample the same on every redraw and spread over all markets.
        let seed = 1;
        const rand = () => ((seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) / 2 ** 32);
        const picked: Array<{ m: number; i: number }> = [];
        let seen = 0;
        d.markets.forEach((mk, m) => {
            const n = Math.floor(mk.stats.length / SPLIT_STRIDE);
            for (let i = 0; i < n; i += 1) {
                if (!Number.isFinite(mk.stats[i * SPLIT_STRIDE + SplitStat.isNet]!)) continue;
                seen += 1;
                if (picked.length < MAX_DOTS) picked.push({ m, i });
                else {
                    const j = Math.floor(rand() * seen);
                    if (j < MAX_DOTS) picked[j] = { m, i };
                }
            }
        });
        const dots = picked.flatMap(({ m, i }) => {
            const mk = d.markets[m]!;
            const c = checkCombo(mk.stats, mk.axes, i, d.spans, d.rules);
            if (!c) return [];
            const o = i * SPLIT_STRIDE;
            return [{ m, i, c, x: (mk.stats[o + SplitStat.isNet]! / d.capital) * 100, y: (mk.stats[o + SplitStat.oosNet]! / d.capital) * 100 }];
        });
        if (!dots.length) return scatter.replaceChildren();
        const pad = (lo: number, hi: number) => {
            const p = (hi - lo || 1) * 0.08;
            return [lo - p, hi + p] as const;
        };
        const [x0, x1] = pad(Math.min(0, ...dots.map((p) => p.x)), Math.max(0, ...dots.map((p) => p.x)));
        const [y0, y1] = pad(Math.min(0, ...dots.map((p) => p.y)), Math.max(0, ...dots.map((p) => p.y)));
        const fx = (v: number) => ((v - x0) / (x1 - x0)) * 1000;
        const fy = (v: number) => ((y1 - v) / (y1 - y0)) * 1000;
        const ns = 'http://www.w3.org/2000/svg';
        const svg = document.createElementNS(ns, 'svg');
        svg.setAttribute('viewBox', '0 0 1000 1000');
        svg.setAttribute('preserveAspectRatio', 'none');
        const path = (d: string, at: Record<string, string>) => {
            const p = document.createElementNS(ns, 'path');
            p.setAttribute('d', d);
            p.setAttribute('fill', 'none');
            for (const [k, v] of Object.entries(at)) p.setAttribute(k, v);
            svg.append(p);
        };
        path(`M${fx(0)} 0V1000M0 ${fy(0)}H1000`, { stroke: 'var(--vela-border-strong)' });
        // Out of sample is shorter: at the same pace it makes `oos / is` of the in-sample result.
        const k = d.spans.oos / d.spans.is;
        path(`M${fx(x0)} ${fy(x0 * k)}L${fx(x1)} ${fy(x1 * k)}`, { stroke: 'var(--vela-fg-muted)', 'stroke-dasharray': '5 4' });
        const pts = (list: typeof dots) => list.map((p) => `M${fx(p.x).toFixed(1)} ${fy(p.y).toFixed(1)}h0`).join('');
        const groups: Array<[typeof dots, string]> = [
            [dots.filter((p) => p.c.cut && p.c.cut !== 'oosLoss'), 'var(--vela-fg-faint)'],
            [dots.filter((p) => p.c.cut === 'oosLoss'), 'var(--zj-loss)'],
            [dots.filter((p) => !p.c.cut), 'var(--zj-profit)'],
        ];
        const rings = dots.filter((p) => p.c.peak);
        if (rings.length) path(pts(rings), { stroke: 'var(--vela-warning, #e5a00d)', 'stroke-width': '11', 'stroke-linecap': 'round' });
        if (rings.length) path(pts(rings), { stroke: 'var(--vela-surface-sunken)', 'stroke-width': '8', 'stroke-linecap': 'round' });
        for (const [list, color] of groups) if (list.length) path(pts(list), { stroke: color, 'stroke-width': '6', 'stroke-linecap': 'round', opacity: dots.length > 800 ? '0.7' : '0.9' });

        const labels: HTMLElement[] = [];
        const tick = (cls: string, text: string, pos: Record<string, string>) => {
            const t = el('span', `zo-axis ${cls}`, text);
            Object.assign(t.style, pos);
            labels.push(t);
        };
        for (const v of [y0 * 0.9, 0, y1 * 0.9]) tick('zo-ylab', fmtPct(v), { top: `${fy(v) / 10}%` });
        for (const v of [x0 * 0.9, 0, x1 * 0.9]) tick('zo-xlab', fmtPct(v), { left: `${fx(v) / 10}%` });
        const hit = el('div', 'zo-hit');
        hit.addEventListener('pointermove', (e) => {
            const r = hit.getBoundingClientRect();
            const px = ((e.clientX - r.left) / r.width) * 1000;
            const py = ((e.clientY - r.top) / r.height) * 1000;
            let best = dots[0]!;
            let bestD = Infinity;
            for (const p of dots) {
                const dx = ((fx(p.x) - px) * r.width) / 1000;
                const dy = ((fy(p.y) - py) * r.height) / 1000;
                const dd = dx * dx + dy * dy;
                if (dd < bestD) {
                    bestD = dd;
                    best = p;
                }
            }
            if (bestD > 18 * 18) return tip.hide();
            const mk = d.markets[best.m]!;
            const inputs = combinationAt({}, mk.axes, best.i);
            tip.show(e, [
                { text: mk.label, bold: true },
                { text: `IS ${fmtPct(best.x)} · OOS ${fmtPct(best.y)}`, tone: best.y >= 0 ? 'profit' : 'loss' },
                { text: Object.entries(inputs).map(([key, v]) => `${key} ${String(v)}`).join(' · '), tone: 'muted' },
                { text: best.c.cut ? cutLabel(best.c.cut, d.rules) : 'Holds up', tone: best.c.cut ? 'warn' : 'profit' },
                ...(best.c.peak ? [{ text: '⚠ Lone peak: its neighbors did far worse', tone: 'warn' as const }] : []),
            ]);
        });
        hit.addEventListener('pointerleave', () => tip.hide());
        scatter.replaceChildren(svg, ...labels, hit);
        const sw = (bg: string, text: string, ring = false) => {
            const i = el('i', 'zc-solid');
            i.style.cssText = ring ? `background:none;box-shadow:inset 0 0 0 1.5px ${bg};border-radius:50%` : `background:${bg};border-radius:50%`;
            return el('span', '', i, text);
        };
        const dash = el('i', 'zc-dash');
        dash.style.setProperty('--zc-c', 'var(--vela-fg-muted)');
        scatterLegend.replaceChildren(
            sw('var(--zj-profit)', 'Holds up'),
            sw('var(--zj-loss)', 'OOS loses'),
            sw('var(--vela-fg-faint)', 'Other cuts'),
            sw('var(--vela-warning, #e5a00d)', 'Lone peak (warning)', true),
            el('span', '', dash, 'Same pace as in sample'),
            ...(seen > dots.length ? [el('span', '', `${dots.length.toLocaleString('en-US')} of ${seen.toLocaleString('en-US')} shown`)] : []),
        );
    };

    return {
        el: root,
        update(next) {
            data = next;
            const sum = next.markets.reduce<SplitSummary | null>((acc, mk) => {
                const s = summarizeSplit(mk.stats, mk.axes, next.spans, next.rules);
                if (!acc) return s;
                const cutsSum = { ...acc.cuts };
                for (const k of Object.keys(cutsSum) as Cut[]) cutsSum[k] += s.cuts[k];
                return { combos: acc.combos + s.combos, holds: acc.holds + s.holds, profitableOos: acc.profitableOos + s.profitableOos, medianOos: null, cuts: cutsSum, flagged: acc.flagged + s.flagged };
            }, null) ?? summarizeSplit(new Float64Array(0), [], next.spans, next.rules);
            if (next.markets.length > 1) sum.medianOos = medianOos(next.markets);
            hideSwitch.setChecked(next.hideOverfit);
            renderTiles(sum, next);
            renderScatter(next);
            renderCuts(sum, next);
        },
        destroy() {
            tip.hide();
            peakSwitch.destroy();
            hideSwitch.destroy();
        },
    };
}
