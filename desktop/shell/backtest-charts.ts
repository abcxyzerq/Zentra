/**
 * Canvas charts for the redesigned Backtest panel. All colors and typography are read from live
 * `--vela-*` CSS tokens on the host container so Dark, Light, and Pastel themes stay in sync.
 */
import type { PnlDistBin, TradeDetailRow } from '../algo/backtest-report';
import type { DistSeries, MonteCarloResult, SimulatedPathSummary } from '../algo/monte-carlo';
import { money } from '../lib/format';

interface ThemeColors {
    profit: string;
    loss: string;
    accent: string;
    warn: string;
    fg: string;
    fgBright: string;
    fgMuted: string;
    border: string;
    grid: string;
    surface: string;
    bandOuter: string;
    bandInner: string;
    font: string;
    dark: boolean;
}

function isDarkColor(color: string): boolean {
    const m = color.match(/\d+(\.\d+)?/g);
    if (!m || m.length < 3) return true;
    const [r, g, b] = [Number(m[0]), Number(m[1]), Number(m[2])];
    return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
}

function readTheme(host: HTMLElement): ThemeColors {
    const cs = getComputedStyle(host);
    const val = (name: string, fallback: string) => cs.getPropertyValue(name).trim() || fallback;
    const bg = val('--vela-bg', val('--vela-surface-sunken', '#151619'));
    const dark = isDarkColor(bg);
    return {
        profit: val('--vela-profit', val('--vela-up', '#089981')),
        loss: val('--vela-loss', val('--vela-down', '#f23645')),
        accent: val('--vela-accent', '#2962ff'),
        warn: val('--vela-warning', '#ff9800'),
        fg: val('--vela-fg', dark ? '#d1d4dc' : '#3d3b4a'),
        fgBright: val('--vela-fg-bright', dark ? '#f0f3fa' : '#1d1b28'),
        fgMuted: val('--vela-fg-muted', dark ? '#868a96' : '#6c6a7a'),
        border: val('--vela-border', dark ? '#2a2b30' : '#e4e3ec'),
        grid: dark ? 'rgba(255,255,255,0.06)' : 'rgba(29,27,40,0.07)',
        surface: val('--vela-surface-elev', dark ? '#1c1d20' : '#ffffff'),
        bandOuter: dark ? 'rgba(240,243,250,0.06)' : 'rgba(29,27,40,0.06)',
        bandInner: dark ? 'rgba(240,243,250,0.12)' : 'rgba(29,27,40,0.12)',
        font: val('--vela-font', 'sans-serif'),
        dark,
    };
}

function withAlpha(color: string, alpha: number): string {
    const c = color.trim();
    if (c.startsWith('#')) {
        const hex = c.slice(1);
        const full = hex.length === 3 ? hex.split('').map((x) => x + x).join('') : hex;
        if (full.length === 6) {
            const r = parseInt(full.slice(0, 2), 16);
            const g = parseInt(full.slice(2, 4), 16);
            const b = parseInt(full.slice(4, 6), 16);
            return `rgba(${r},${g},${b},${alpha})`;
        }
    }
    const nums = c.match(/\d+(\.\d+)?/g);
    if (nums && nums.length >= 3) {
        return `rgba(${nums[0]},${nums[1]},${nums[2]},${alpha})`;
    }
    return color;
}

function prepCanvas(canvas: HTMLCanvasElement): { ctx: CanvasRenderingContext2D; w: number; h: number } | null {
    const rect = canvas.getBoundingClientRect();
    const w = Math.floor(rect.width);
    const h = Math.floor(rect.height);
    if (w < 8 || h < 8) return null;
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    return { ctx, w, h };
}

function fmtCompact(v: number): string {
    const abs = Math.abs(v);
    if (abs >= 1_000_000) return `${(v / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`;
    if (abs >= 1_000) return `${(v / 1_000).toFixed(1).replace(/\.0$/, '')}k`;
    return String(Math.round(v));
}

function fmtSignedUsd(v: number): string {
    return `${v > 0 ? '+' : v < 0 ? '−' : ''}${money(Math.abs(v))}`;
}

export interface ChartTooltip {
    show(e: MouseEvent, lines: Array<{ text: string; tone?: 'profit' | 'loss' | 'muted' | 'accent' | 'warn'; bold?: boolean }>): void;
    hide(): void;
    destroy(): void;
}

export function createChartTooltip(host: HTMLElement): ChartTooltip {
    const tip = document.createElement('div');
    tip.className = 'zb-chart-tip';
    tip.hidden = true;
    host.append(tip);

    return {
        show(e, lines) {
            tip.replaceChildren(
                ...lines.map((ln) => {
                    const row = document.createElement('div');
                    row.className = `zb-tip-row${ln.bold ? ' zb-tip-b' : ''}${ln.tone ? ` zb-tip-${ln.tone}` : ''}`;
                    row.textContent = ln.text;
                    return row;
                }),
            );
            tip.hidden = false;
            const pad = 12;
            const rect = tip.getBoundingClientRect();
            let x = e.clientX + pad;
            let y = e.clientY + pad;
            if (x + rect.width > window.innerWidth - 8) x = Math.max(8, e.clientX - rect.width - pad);
            if (y + rect.height > window.innerHeight - 8) y = Math.max(8, e.clientY - rect.height - pad);
            tip.style.left = `${x}px`;
            tip.style.top = `${y}px`;
        },
        hide() {
            tip.hidden = true;
        },
        destroy() {
            tip.remove();
        },
    };
}

function watchCanvas(canvas: HTMLCanvasElement, draw: () => void): () => void {
    if (typeof ResizeObserver === 'undefined') return () => {};
    const ro = new ResizeObserver(() => draw());
    ro.observe(canvas);
    return () => ro.disconnect();
}

// ── 1. Equity / Drawdown Area Chart ──────────────────────────────────────────────────────────────

export interface EquityChartHandle {
    el: HTMLCanvasElement;
    setData(points: ReadonlyArray<{ x: number; y: number }>, mode: 'equity' | 'drawdown'): void;
    redraw(): void;
    destroy(): void;
}

export function createEquityAreaChart(host: HTMLElement, tip: ChartTooltip): EquityChartHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let data: ReadonlyArray<{ x: number; y: number }> = [];
    let mode: 'equity' | 'drawdown' = 'equity';
    let geom: Array<{ x: number; y: number; rawX: number; rawY: number }> = [];

    const draw = (hoverIdx = -1) => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        if (!data.length) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('No data in range', w / 2, h / 2);
            geom = [];
            return;
        }
        const pad = { l: 10, r: 52, t: 12, b: 22 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);

        let minV = 0;
        let maxV = 0;
        for (const pt of data) {
            if (pt.y < minV) minV = pt.y;
            if (pt.y > maxV) maxV = pt.y;
        }
        const span = Math.max(10, maxV - minV);
        minV -= span * 0.08;
        maxV += span * 0.08;
        if (mode === 'drawdown') maxV = Math.max(0, maxV * 0.1);

        const xOf = (i: number) => (data.length === 1 ? pad.l + cw / 2 : pad.l + (i / (data.length - 1)) * cw);
        const yOf = (v: number) => pad.t + ch - ((v - minV) / (maxV - minV || 1)) * ch;
        const y0 = Math.max(pad.t, Math.min(pad.t + ch, yOf(0)));

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `11px ${th.font}`;
        ctx.textAlign = 'left';
        for (let i = 0; i <= 4; i += 1) {
            const v = minV + ((maxV - minV) * i) / 4;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(fmtCompact(v), w - pad.r + 6, y + 3.5);
        }

        geom = data.map((pt, i) => ({ x: xOf(i), y: yOf(pt.y), rawX: pt.x, rawY: pt.y }));

        // Positive fill & line (above 0)
        if (y0 > pad.t) {
            ctx.save();
            ctx.beginPath();
            ctx.rect(pad.l, pad.t, cw, y0 - pad.t);
            ctx.clip();
            const gPos = ctx.createLinearGradient(0, pad.t, 0, y0);
            gPos.addColorStop(0, withAlpha(th.profit, 0.36));
            gPos.addColorStop(1, withAlpha(th.profit, 0.02));
            ctx.beginPath();
            ctx.moveTo(geom[0]!.x, y0);
            for (const g of geom) ctx.lineTo(g.x, g.y);
            ctx.lineTo(geom[geom.length - 1]!.x, y0);
            ctx.closePath();
            ctx.fillStyle = gPos;
            ctx.fill();
            ctx.beginPath();
            geom.forEach((g, i) => (i ? ctx.lineTo(g.x, g.y) : ctx.moveTo(g.x, g.y)));
            ctx.strokeStyle = th.profit;
            ctx.lineWidth = 1.8;
            ctx.stroke();
            ctx.restore();
        }

        // Negative fill & line (below 0)
        if (y0 < pad.t + ch) {
            ctx.save();
            ctx.beginPath();
            ctx.rect(pad.l, y0, cw, pad.t + ch - y0);
            ctx.clip();
            const gNeg = ctx.createLinearGradient(0, y0, 0, pad.t + ch);
            gNeg.addColorStop(0, withAlpha(th.loss, 0.08));
            gNeg.addColorStop(1, withAlpha(th.loss, 0.4));
            ctx.beginPath();
            ctx.moveTo(geom[0]!.x, y0);
            for (const g of geom) ctx.lineTo(g.x, g.y);
            ctx.lineTo(geom[geom.length - 1]!.x, y0);
            ctx.closePath();
            ctx.fillStyle = gNeg;
            ctx.fill();
            ctx.beginPath();
            geom.forEach((g, i) => (i ? ctx.lineTo(g.x, g.y) : ctx.moveTo(g.x, g.y)));
            ctx.strokeStyle = th.loss;
            ctx.lineWidth = 1.8;
            ctx.stroke();
            ctx.restore();
        }

        // X date labels
        ctx.fillStyle = th.fgMuted;
        ctx.textAlign = 'center';
        const ticks = Math.max(2, Math.min(8, Math.floor(cw / 78)));
        for (let t = 0; t < ticks; t += 1) {
            const idx = Math.min(geom.length - 1, Math.round((t / (ticks - 1)) * (geom.length - 1)));
            const g = geom[idx]!;
            const lbl = new Date(g.rawX).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
            ctx.fillText(lbl, g.x, h - 5);
        }

        if (hoverIdx >= 0 && geom[hoverIdx]) {
            const g = geom[hoverIdx]!;
            ctx.save();
            ctx.strokeStyle = th.fgMuted;
            ctx.setLineDash([3, 3]);
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(g.x, pad.t);
            ctx.lineTo(g.x, pad.t + ch);
            ctx.stroke();
            ctx.restore();
            ctx.beginPath();
            ctx.arc(g.x, g.y, 4, 0, Math.PI * 2);
            ctx.fillStyle = g.rawY >= 0 ? th.profit : th.loss;
            ctx.fill();
        }
    };

    const onMove = (e: MouseEvent) => {
        if (!geom.length) return;
        const rect = canvas.getBoundingClientRect();
        const mx = e.clientX - rect.left;
        let best = 0;
        let dist = Infinity;
        for (let i = 0; i < geom.length; i += 1) {
            const d = Math.abs(geom[i]!.x - mx);
            if (d < dist) {
                dist = d;
                best = i;
            }
        }
        draw(best);
        const g = geom[best]!;
        const whenStr = new Date(g.rawX).toLocaleString('en-GB', { day: '2-digit', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
        tip.show(e, [
            { text: whenStr, tone: 'muted' },
            { text: `${mode === 'equity' ? 'Net P&L' : 'Drawdown'}: ${fmtSignedUsd(g.rawY)}`, tone: g.rawY >= 0 ? 'profit' : 'loss', bold: true },
        ]);
    };
    const onLeave = () => {
        tip.hide();
        draw(-1);
    };
    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, () => draw(-1));

    return {
        el: canvas,
        setData(points, nextMode) {
            data = points;
            mode = nextMode;
            draw(-1);
        },
        redraw: () => draw(-1),
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}

// ── 2. Signed Bar Chart (Net Daily P&L / Weekday Performance) ───────────────────────────────────

export interface SignedBarItem {
    label: string;
    value: number;
    sub?: string;
}

export interface SignedBarChartHandle {
    el: HTMLCanvasElement;
    setData(items: readonly SignedBarItem[]): void;
    redraw(): void;
    destroy(): void;
}

export function createSignedBarChart(host: HTMLElement, tip: ChartTooltip): SignedBarChartHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let items: readonly SignedBarItem[] = [];
    let hitBoxes: Array<{ x: number; w: number; item: SignedBarItem }> = [];

    const draw = () => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        if (!items.length) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('No closed trades', w / 2, h / 2);
            hitBoxes = [];
            return;
        }
        const pad = { l: 42, r: 10, t: 10, b: 22 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);

        let minV = 0;
        let maxV = 0;
        for (const d of items) {
            if (d.value < minV) minV = d.value;
            if (d.value > maxV) maxV = d.value;
        }
        if (maxV === 0 && minV === 0) maxV = 100;
        const padTop = Math.max(10, (maxV - minV) * 0.12);
        maxV += padTop;
        minV = minV < 0 ? minV - padTop : 0;

        const yOf = (v: number) => pad.t + ch - ((v - minV) / (maxV - minV || 1)) * ch;
        const y0 = yOf(0);

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10.5px ${th.font}`;
        ctx.textAlign = 'right';
        for (let i = 0; i <= 3; i += 1) {
            const v = minV + ((maxV - minV) * i) / 3;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(fmtCompact(v), pad.l - 6, y + 3.5);
        }

        const slot = cw / items.length;
        const bw = Math.max(3, Math.min(28, slot * 0.56));
        hitBoxes = [];
        const labelEvery = Math.max(1, Math.ceil(items.length / Math.max(3, Math.floor(cw / 54))));

        items.forEach((d, i) => {
            const cx = pad.l + slot * (i + 0.5);
            const y = yOf(d.value);
            const top = Math.min(y, y0);
            const bh = Math.max(d.value === 0 ? 1 : 2, Math.abs(y - y0));
            ctx.fillStyle = d.value >= 0 ? th.profit : th.loss;
            ctx.fillRect(cx - bw / 2, top, bw, bh);
            hitBoxes.push({ x: cx - slot / 2, w: slot, item: d });
            if (items.length <= 7 || i % labelEvery === 0) {
                ctx.fillStyle = th.fgMuted;
                ctx.textAlign = 'center';
                ctx.fillText(d.label, cx, h - 5);
            }
        });
    };

    const onMove = (e: MouseEvent) => {
        const mx = e.clientX - canvas.getBoundingClientRect().left;
        const hit = hitBoxes.find((b) => mx >= b.x && mx <= b.x + b.w);
        if (!hit) {
            tip.hide();
            return;
        }
        const lines: Parameters<ChartTooltip['show']>[1] = [
            { text: hit.item.label, tone: 'muted' },
            { text: fmtSignedUsd(hit.item.value), tone: hit.item.value >= 0 ? 'profit' : 'loss', bold: true },
        ];
        if (hit.item.sub) lines.push({ text: hit.item.sub, tone: 'muted' });
        tip.show(e, lines);
    };
    const onLeave = () => tip.hide();
    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, draw);

    return {
        el: canvas,
        setData(next) {
            items = next;
            draw();
        },
        redraw: draw,
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}

// ── 3. P&L Distribution Histogram ────────────────────────────────────────────────────────────────

export interface PnlHistogramHandle {
    el: HTMLCanvasElement;
    setData(bins: readonly PnlDistBin[], markers: { avgWin: number | null; avgLoss: number | null; avgTrade: number | null }): void;
    redraw(): void;
    destroy(): void;
}

export function createPnlHistogramChart(host: HTMLElement, tip: ChartTooltip): PnlHistogramHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let bins: readonly PnlDistBin[] = [];
    let markers: { avgWin: number | null; avgLoss: number | null; avgTrade: number | null } = { avgWin: null, avgLoss: null, avgTrade: null };
    let hitBoxes: Array<{ x: number; w: number; bin: PnlDistBin }> = [];

    const draw = () => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        if (!bins.length) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('No closed trades', w / 2, h / 2);
            hitBoxes = [];
            return;
        }
        const pad = { l: 32, r: 10, t: 10, b: 24 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);
        const maxCount = Math.max(1, ...bins.map((b) => b.count)) * 1.15;
        const yOf = (v: number) => pad.t + ch - (v / maxCount) * ch;

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10.5px ${th.font}`;
        ctx.textAlign = 'right';
        for (let i = 0; i <= 3; i += 1) {
            const v = (maxCount * i) / 3;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(String(Math.round(v)), pad.l - 6, y + 3.5);
        }

        const slot = cw / bins.length;
        const bw = Math.max(4, Math.min(24, slot * 0.62));
        const minEdge = bins[0]!.min;
        const maxEdge = bins[bins.length - 1]!.max;
        const xVal = (val: number) => pad.l + ((val - minEdge) / (maxEdge - minEdge || 1)) * cw;

        // Zero divider
        const zx = xVal(0);
        if (zx >= pad.l && zx <= pad.l + cw) {
            ctx.save();
            ctx.setLineDash([4, 4]);
            ctx.strokeStyle = th.fgMuted;
            ctx.beginPath();
            ctx.moveTo(zx, pad.t);
            ctx.lineTo(zx, pad.t + ch);
            ctx.stroke();
            ctx.restore();
        }

        // Marker lines (avg win, avg loss, avg trade)
        const drawMarker = (v: number | null, color: string) => {
            if (v === null) return;
            const x = xVal(v);
            if (x < pad.l || x > pad.l + cw) return;
            ctx.save();
            ctx.setLineDash([3, 3]);
            ctx.strokeStyle = color;
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.moveTo(x, pad.t);
            ctx.lineTo(x, pad.t + ch);
            ctx.stroke();
            ctx.restore();
        };
        drawMarker(markers.avgLoss, th.loss);
        drawMarker(markers.avgWin, th.profit);
        drawMarker(markers.avgTrade, th.fgBright);

        hitBoxes = [];
        const every = Math.max(1, Math.ceil(bins.length / Math.max(3, Math.floor(cw / 58))));
        bins.forEach((b, i) => {
            const cx = pad.l + slot * (i + 0.5);
            const y = yOf(b.count);
            if (b.count > 0) {
                ctx.fillStyle = b.neg ? th.loss : th.profit;
                ctx.fillRect(cx - bw / 2, y, bw, pad.t + ch - y);
            }
            hitBoxes.push({ x: cx - slot / 2, w: slot, bin: b });
            if (i % every === 0) {
                ctx.fillStyle = th.fgMuted;
                ctx.textAlign = 'center';
                ctx.fillText(fmtCompact(b.min), cx, h - 6);
            }
        });
    };

    const onMove = (e: MouseEvent) => {
        const mx = e.clientX - canvas.getBoundingClientRect().left;
        const hit = hitBoxes.find((b) => mx >= b.x && mx <= b.x + b.w);
        if (!hit) {
            tip.hide();
            return;
        }
        tip.show(e, [
            { text: `${fmtSignedUsd(hit.bin.min)} to ${fmtSignedUsd(hit.bin.max)}`, tone: 'muted' },
            { text: `${hit.bin.count} ${hit.bin.count === 1 ? 'trade' : 'trades'}`, bold: true, tone: hit.bin.neg ? 'loss' : 'profit' },
        ]);
    };
    const onLeave = () => tip.hide();
    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, draw);

    return {
        el: canvas,
        setData(nextBins, nextMarkers) {
            bins = nextBins;
            markers = nextMarkers;
            draw();
        },
        redraw: draw,
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}

// ── 4. Win Rate Donut Chart ──────────────────────────────────────────────────────────────────────

export interface WinRateDonutHandle {
    el: HTMLCanvasElement;
    setData(wins: number, losses: number, breakeven: number): void;
    redraw(): void;
    destroy(): void;
}

export function createWinRateDonut(host: HTMLElement): WinRateDonutHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let wins = 0;
    let losses = 0;
    let breakeven = 0;

    const draw = () => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        const total = wins + losses + breakeven;
        const cx = w / 2;
        const cy = h / 2;
        const r = Math.max(18, Math.min(w, h) / 2 - 14);
        ctx.lineWidth = Math.max(10, Math.min(18, r * 0.25));

        if (!total) {
            ctx.beginPath();
            ctx.arc(cx, cy, r, 0, Math.PI * 2);
            ctx.strokeStyle = th.border;
            ctx.stroke();
        } else {
            const start = -Math.PI / 2;
            const winAngle = (wins / total) * Math.PI * 2;
            const lossAngle = (losses / total) * Math.PI * 2;
            if (winAngle > 0) {
                ctx.beginPath();
                ctx.arc(cx, cy, r, start, start + winAngle);
                ctx.strokeStyle = th.profit;
                ctx.stroke();
            }
            if (lossAngle > 0) {
                ctx.beginPath();
                ctx.arc(cx, cy, r, start + winAngle, start + winAngle + lossAngle);
                ctx.strokeStyle = th.loss;
                ctx.stroke();
            }
            if (breakeven > 0) {
                ctx.beginPath();
                ctx.arc(cx, cy, r, start + winAngle + lossAngle, start + Math.PI * 2);
                ctx.strokeStyle = th.fgMuted;
                ctx.stroke();
            }
        }
        ctx.fillStyle = th.fgBright;
        ctx.font = `600 20px ${th.font}`;
        ctx.textAlign = 'center';
        ctx.fillText(total ? `${Math.round((wins / total) * 100)}%` : '—', cx, cy + 2);
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10px ${th.font}`;
        ctx.fillText('WIN RATE', cx, cy + 16);
    };

    const offWatch = watchCanvas(canvas, draw);
    return {
        el: canvas,
        setData(w, l, be) {
            wins = w;
            losses = l;
            breakeven = be;
            draw();
        },
        redraw: draw,
        destroy: offWatch,
    };
}

// ── 5. Duration vs P&L Scatter Plot ──────────────────────────────────────────────────────────────

export interface DurationScatterHandle {
    el: HTMLCanvasElement;
    setData(trades: readonly TradeDetailRow[]): void;
    redraw(): void;
    destroy(): void;
}

export function createDurationScatterChart(host: HTMLElement, tip: ChartTooltip): DurationScatterHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let trades: readonly TradeDetailRow[] = [];
    let pts: Array<{ x: number; y: number; trade: TradeDetailRow }> = [];

    const draw = () => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        if (!trades.length) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('No closed trades', w / 2, h / 2);
            pts = [];
            return;
        }
        const pad = { l: 46, r: 16, t: 12, b: 26 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);

        const maxBars = Math.max(5, ...trades.map((t) => t.bars)) * 1.05;
        let minPnl = 0;
        let maxPnl = 0;
        for (const t of trades) {
            if (t.net < minPnl) minPnl = t.net;
            if (t.net > maxPnl) maxPnl = t.net;
        }
        const maxAbs = Math.max(Math.abs(minPnl), Math.abs(maxPnl), 10) * 1.15;
        minPnl = -maxAbs;
        maxPnl = maxAbs;

        const xOf = (b: number) => pad.l + (b / maxBars) * cw;
        const yOf = (v: number) => pad.t + ch - ((v - minPnl) / (maxPnl - minPnl || 1)) * ch;

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10.5px ${th.font}`;
        ctx.textAlign = 'right';
        for (let i = 0; i <= 4; i += 1) {
            const v = minPnl + ((maxPnl - minPnl) * i) / 4;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(fmtCompact(v), pad.l - 6, y + 3.5);
        }

        ctx.textAlign = 'center';
        const xTicks = 5;
        for (let i = 0; i <= xTicks; i += 1) {
            const b = Math.round((maxBars * i) / xTicks);
            ctx.fillText(String(b), xOf(b), h - 6);
        }

        // Linear regression trendline
        if (trades.length >= 2) {
            let sx = 0;
            let sy = 0;
            let sxx = 0;
            let sxy = 0;
            for (const t of trades) {
                sx += t.bars;
                sy += t.net;
                sxx += t.bars * t.bars;
                sxy += t.bars * t.net;
            }
            const denom = trades.length * sxx - sx * sx;
            if (Math.abs(denom) > 1e-9) {
                const slope = (trades.length * sxy - sx * sy) / denom;
                const intercept = (sy - slope * sx) / trades.length;
                ctx.save();
                ctx.setLineDash([5, 5]);
                ctx.strokeStyle = th.fgMuted;
                ctx.lineWidth = 1.3;
                ctx.beginPath();
                ctx.moveTo(xOf(0), yOf(Math.max(minPnl, Math.min(maxPnl, intercept))));
                ctx.lineTo(xOf(maxBars), yOf(Math.max(minPnl, Math.min(maxPnl, intercept + slope * maxBars))));
                ctx.stroke();
                ctx.restore();
            }
        }

        pts = trades.map((trade) => ({ x: xOf(trade.bars), y: yOf(trade.net), trade }));
        for (const pt of pts) {
            ctx.beginPath();
            ctx.arc(pt.x, pt.y, 3.5, 0, Math.PI * 2);
            ctx.fillStyle = pt.trade.net >= 0 ? th.profit : th.loss;
            ctx.fill();
        }
    };

    const onMove = (e: MouseEvent) => {
        const rect = canvas.getBoundingClientRect();
        const mx = e.clientX - rect.left;
        const my = e.clientY - rect.top;
        let best = 14;
        let hit: { trade: TradeDetailRow } | null = null;
        for (const pt of pts) {
            const d = Math.hypot(pt.x - mx, pt.y - my);
            if (d < best) {
                best = d;
                hit = pt;
            }
        }
        if (!hit) {
            tip.hide();
            return;
        }
        const t = hit.trade;
        const dt = new Date(t.openedAt).toLocaleString('en-GB', { weekday: 'short', day: '2-digit', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
        tip.show(e, [
            { text: `Trade #${t.num} · ${t.side === 'long' ? 'Long' : 'Short'}`, bold: true },
            { text: `P&L: ${fmtSignedUsd(t.net)}`, tone: t.net >= 0 ? 'profit' : 'loss', bold: true },
            { text: `${dt} · ${t.bars} ${t.bars === 1 ? 'bar' : 'bars'}`, tone: 'muted' },
        ]);
    };
    const onLeave = () => tip.hide();
    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, draw);

    return {
        el: canvas,
        setData(next) {
            trades = next;
            draw();
        },
        redraw: draw,
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}

// ── 6. Monte Carlo Interactive Paths & Bands Chart ───────────────────────────────────────────────

export type McPathDisplay = 'both' | 'paths' | 'bands';

export interface McPathsChartHandle {
    el: HTMLCanvasElement;
    setData(sim: MonteCarloResult, style: McPathDisplay, pinnedIdx: number): void;
    setStyle(style: McPathDisplay): void;
    setPinned(idx: number): void;
    redraw(): void;
    destroy(): void;
}

export function createMonteCarloPathsChart(
    host: HTMLElement,
    tip: ChartTooltip,
    onPinChange: (idx: number, path: SimulatedPathSummary | null) => void,
): McPathsChartHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas zb-mc-canvas';
    let sim: MonteCarloResult | null = null;
    let style: McPathDisplay = 'both';
    let pinnedIdx = -1;
    let geom: { pad: { l: number; r: number; t: number; b: number }; cw: number; ch: number; n: number; yOf: (v: number) => number; xOf: (i: number) => number } | null = null;

    const draw = (hoverIdx = -1, hoverPathIdx = -1) => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        if (!sim || !sim.tradeCount) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('Gathering runs…', w / 2, h / 2);
            geom = null;
            return;
        }
        const { sampledPaths, percentiles, actualCurve } = sim;
        const n = sim.tradeCount;
        const pad = { l: 46, r: 14, t: 14, b: 24 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);

        let minV = 0;
        let maxV = 0;
        for (const run of sampledPaths) {
            for (const v of run.curve) {
                if (v < minV) minV = v;
                if (v > maxV) maxV = v;
            }
        }
        for (const v of actualCurve) {
            if (v < minV) minV = v;
            if (v > maxV) maxV = v;
        }
        const span = Math.max(50, maxV - minV);
        minV -= span * 0.08;
        maxV += span * 0.08;

        const xOf = (i: number) => (n === 1 ? pad.l + cw / 2 : pad.l + (i / (n - 1)) * cw);
        const yOf = (v: number) => pad.t + ch - ((v - minV) / (maxV - minV || 1)) * ch;
        geom = { pad, cw, ch, n, xOf, yOf };

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10.5px ${th.font}`;
        ctx.textAlign = 'right';
        for (let t = 0; t <= 4; t += 1) {
            const v = minV + ((maxV - minV) * t) / 4;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(fmtCompact(v), pad.l - 6, y + 3.5);
        }

        const y0 = yOf(0);
        if (y0 >= pad.t && y0 <= pad.t + ch) {
            ctx.save();
            ctx.strokeStyle = withAlpha(th.fgMuted, 0.28);
            ctx.setLineDash([2, 3]);
            ctx.beginPath();
            ctx.moveTo(pad.l, y0);
            ctx.lineTo(w - pad.r, y0);
            ctx.stroke();
            ctx.restore();
        }

        // 1. Percentile fan bands
        if (style !== 'paths') {
            const drawBand = (hi: readonly number[], lo: readonly number[], fill: string) => {
                ctx.beginPath();
                for (let i = 0; i < n; i += 1) {
                    if (i) ctx.lineTo(xOf(i), yOf(hi[i]!));
                    else ctx.moveTo(xOf(i), yOf(hi[i]!));
                }
                for (let i = n - 1; i >= 0; i -= 1) ctx.lineTo(xOf(i), yOf(lo[i]!));
                ctx.closePath();
                ctx.fillStyle = fill;
                ctx.fill();
            };
            drawBand(percentiles.p95, percentiles.p5, th.bandOuter);
            drawBand(percentiles.p75, percentiles.p25, th.bandInner);
        }

        // 2. Individual simulated paths (background lines dim slightly when a line is focused)
        const hasFocus = hoverPathIdx >= 0 || pinnedIdx >= 0;
        if (style !== 'bands') {
            const baseAlpha = style === 'paths' ? (th.dark ? 0.34 : 0.42) : th.dark ? 0.2 : 0.26;
            const alpha = hasFocus ? baseAlpha * 0.45 : baseAlpha;
            ctx.lineWidth = 1;
            sampledPaths.forEach((run, idx) => {
                if (idx === hoverPathIdx || idx === pinnedIdx) return;
                ctx.save();
                ctx.strokeStyle = withAlpha(run.finalNet >= 0 ? th.profit : th.loss, alpha);
                ctx.beginPath();
                for (let i = 0; i < n; i += 1) {
                    if (i) ctx.lineTo(xOf(i), yOf(run.curve[i]!));
                    else ctx.moveTo(xOf(i), yOf(run.curve[i]!));
                }
                ctx.stroke();
                ctx.restore();
            });
        }

        // 3. Median dashed curve
        ctx.save();
        ctx.setLineDash([4, 4]);
        ctx.strokeStyle = withAlpha(th.fgBright, hasFocus ? 0.45 : 0.78);
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        for (let i = 0; i < n; i += 1) {
            if (i) ctx.lineTo(xOf(i), yOf(percentiles.p50[i]!));
            else ctx.moveTo(xOf(i), yOf(percentiles.p50[i]!));
        }
        ctx.stroke();
        ctx.restore();

        // 4. Actual backtest curve
        ctx.save();
        ctx.strokeStyle = withAlpha(th.profit, hasFocus ? 0.65 : 1);
        ctx.lineWidth = 2.1;
        ctx.beginPath();
        for (let i = 0; i < n; i += 1) {
            if (i) ctx.lineTo(xOf(i), yOf(actualCurve[i]!));
            else ctx.moveTo(xOf(i), yOf(actualCurve[i]!));
        }
        ctx.stroke();
        ctx.restore();

        // 5. Pinned path (warm amber)
        if (pinnedIdx >= 0 && sampledPaths[pinnedIdx]) {
            const run = sampledPaths[pinnedIdx]!;
            ctx.beginPath();
            for (let i = 0; i < n; i += 1) {
                if (i) ctx.lineTo(xOf(i), yOf(run.curve[i]!));
                else ctx.moveTo(xOf(i), yOf(run.curve[i]!));
            }
            ctx.strokeStyle = th.warn;
            ctx.lineWidth = 2.2;
            ctx.stroke();
        }

        // 6. Hovered path (accent highlight)
        if (hoverPathIdx >= 0 && hoverPathIdx !== pinnedIdx && sampledPaths[hoverPathIdx]) {
            const run = sampledPaths[hoverPathIdx]!;
            ctx.beginPath();
            for (let i = 0; i < n; i += 1) {
                if (i) ctx.lineTo(xOf(i), yOf(run.curve[i]!));
                else ctx.moveTo(xOf(i), yOf(run.curve[i]!));
            }
            ctx.strokeStyle = th.accent;
            ctx.lineWidth = 2;
            ctx.stroke();
        }

        // X trade # ticks
        ctx.fillStyle = th.fgMuted;
        ctx.textAlign = 'center';
        const xTicks = Math.min(n, Math.max(2, Math.floor(cw / 65)));
        for (let t = 0; t < xTicks; t += 1) {
            const idx = xTicks === 1 ? 0 : Math.round((t / (xTicks - 1)) * (n - 1));
            ctx.fillText(String(idx + 1), xOf(idx), h - 6);
        }

        if (hoverIdx >= 0 && hoverIdx < n) {
            const hx = xOf(hoverIdx);
            ctx.save();
            ctx.strokeStyle = th.fgMuted;
            ctx.setLineDash([3, 3]);
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(hx, pad.t);
            ctx.lineTo(hx, pad.t + ch);
            ctx.stroke();
            ctx.restore();
            ctx.beginPath();
            ctx.arc(hx, yOf(actualCurve[hoverIdx]!), 3.5, 0, Math.PI * 2);
            ctx.fillStyle = th.profit;
            ctx.fill();
            const focusP = hoverPathIdx >= 0 ? hoverPathIdx : pinnedIdx;
            if (focusP >= 0 && sampledPaths[focusP]) {
                ctx.beginPath();
                ctx.arc(hx, yOf(sampledPaths[focusP]!.curve[hoverIdx]!), 4.5, 0, Math.PI * 2);
                ctx.fillStyle = focusP === pinnedIdx ? th.warn : th.accent;
                ctx.fill();
            }
        }
    };

    const hitTest = (mx: number, my: number): { idx: number; pathIdx: number } => {
        if (!geom || !sim) return { idx: -1, pathIdx: -1 };
        const { pad, cw, n, yOf } = geom;
        const idx = n === 1 ? 0 : Math.max(0, Math.min(n - 1, Math.round(((mx - pad.l) / cw) * (n - 1))));
        if (style === 'bands') return { idx, pathIdx: -1 };
        let bestP = -1;
        let bestDist = 18;
        sim.sampledPaths.forEach((run, pIdx) => {
            const dy = Math.abs(yOf(run.curve[idx]!) - my);
            if (dy < bestDist) {
                bestDist = dy;
                bestP = pIdx;
            }
        });
        return { idx, pathIdx: bestP };
    };

    const onMove = (e: MouseEvent) => {
        if (!geom || !sim) return;
        const rect = canvas.getBoundingClientRect();
        const { idx, pathIdx } = hitTest(e.clientX - rect.left, e.clientY - rect.top);
        if (idx < 0) return;
        canvas.style.cursor = pathIdx >= 0 ? 'pointer' : 'crosshair';
        draw(idx, pathIdx);
        const act = sim.actualCurve[idx]!;
        const med = sim.percentiles.p50[idx]!;
        const focusIdx = pathIdx >= 0 ? pathIdx : pinnedIdx;
        const run = focusIdx >= 0 ? sim.sampledPaths[focusIdx] : undefined;

        const lines: Parameters<ChartTooltip['show']>[1] = [
            { text: `Trade #${idx + 1}`, tone: 'muted' },
            { text: `Actual: ${fmtSignedUsd(act)}`, tone: act >= 0 ? 'profit' : 'loss', bold: true },
            { text: `Median: ${fmtSignedUsd(med)}` },
        ];
        if (run) {
            lines.push(
                { text: `Sim #${run.runNo} (${run.tag} · #${run.rankFromTop}/${run.totalRuns})`, tone: focusIdx === pinnedIdx ? 'warn' : 'accent', bold: true },
                { text: `At Trade #${idx + 1}: ${fmtSignedUsd(run.curve[idx]!)}`, tone: run.curve[idx]! >= 0 ? 'profit' : 'loss' },
                { text: `Final: ${fmtSignedUsd(run.finalNet)} · Max DD: −${money(run.maxDd)}`, tone: 'muted' },
            );
        } else {
            lines.push({ text: `P5–P95: ${fmtSignedUsd(sim.percentiles.p5[idx]!)} to ${fmtSignedUsd(sim.percentiles.p95[idx]!)}`, tone: 'muted' });
        }
        tip.show(e, lines);
    };

    const onClick = (e: MouseEvent) => {
        if (!geom || !sim) return;
        const rect = canvas.getBoundingClientRect();
        const { idx, pathIdx } = hitTest(e.clientX - rect.left, e.clientY - rect.top);
        if (pathIdx >= 0) {
            pinnedIdx = pinnedIdx === pathIdx ? -1 : pathIdx;
            onPinChange(pinnedIdx, pinnedIdx >= 0 ? sim.sampledPaths[pinnedIdx] ?? null : null);
            draw(idx, pathIdx);
        }
    };

    const onLeave = () => {
        tip.hide();
        draw(-1, -1);
    };

    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('click', onClick);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, () => draw(-1, -1));

    return {
        el: canvas,
        setData(nextSim, nextStyle, nextPinned) {
            sim = nextSim;
            style = nextStyle;
            pinnedIdx = nextPinned;
            draw(-1, -1);
        },
        setStyle(nextStyle) {
            style = nextStyle;
            draw(-1, -1);
        },
        setPinned(idx) {
            pinnedIdx = idx;
            draw(-1, -1);
        },
        redraw: () => draw(-1, -1),
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('click', onClick);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}

// ── 7. Monte Carlo Distribution Chart (Histogram / Cumulative) ──────────────────────────────────

export interface McDistChartHandle {
    el: HTMLCanvasElement;
    setData(series: DistSeries, mode: 'hist' | 'cum', kind: 'outcome' | 'drawdown', unit: 'usd' | 'pct', capital: number): void;
    redraw(): void;
    destroy(): void;
}

export function createMcDistChart(host: HTMLElement, tip: ChartTooltip): McDistChartHandle {
    const canvas = document.createElement('canvas');
    canvas.className = 'zb-canvas';
    let series: DistSeries = { bins: [], p5: 0, actual: 0, p95: 0 };
    let mode: 'hist' | 'cum' = 'hist';
    let kind: 'outcome' | 'drawdown' = 'outcome';
    let unit: 'usd' | 'pct' = 'usd';
    let capital = 100_000;
    let boxes: Array<{ x: number; w: number; min: number; max: number; count: number; cum: number }> = [];

    const fmtVal = (v: number): string => (unit === 'pct' ? `${((v / Math.max(1, capital)) * 100).toFixed(2)}%` : money(v));
    const fmtAxis = (v: number): string => (unit === 'pct' ? `${((v / Math.max(1, capital)) * 100).toFixed(1)}%` : fmtCompact(v));

    const draw = () => {
        const p = prepCanvas(canvas);
        if (!p) return;
        const { ctx, w, h } = p;
        const th = readTheme(host);
        const { bins } = series;
        if (!bins.length) {
            ctx.fillStyle = th.fgMuted;
            ctx.font = `12px ${th.font}`;
            ctx.textAlign = 'center';
            ctx.fillText('Gathering runs…', w / 2, h / 2);
            boxes = [];
            return;
        }
        const pad = { l: 36, r: 10, t: 18, b: 24 };
        const cw = Math.max(10, w - pad.l - pad.r);
        const ch = Math.max(10, h - pad.t - pad.b);
        const maxY = mode === 'cum' ? 100 : Math.max(1, ...bins.map((b) => b.count)) * 1.15;
        const yOf = (v: number) => pad.t + ch - (v / maxY) * ch;

        ctx.strokeStyle = th.grid;
        ctx.fillStyle = th.fgMuted;
        ctx.font = `10px ${th.font}`;
        ctx.textAlign = 'right';
        for (let i = 0; i <= 2; i += 1) {
            const v = (maxY * i) / 2;
            const y = yOf(v);
            ctx.beginPath();
            ctx.moveTo(pad.l, y);
            ctx.lineTo(w - pad.r, y);
            ctx.stroke();
            ctx.fillText(mode === 'cum' ? `${Math.round(v)}%` : String(Math.round(v)), pad.l - 5, y + 3);
        }

        const slot = cw / bins.length;
        const minEdge = bins[0]!.min;
        const maxEdge = bins[bins.length - 1]!.max;
        const xVal = (v: number) => pad.l + ((v - minEdge) / (maxEdge - minEdge || 1)) * cw;

        boxes = [];
        bins.forEach((b, i) => {
            const x = pad.l + i * slot + 1;
            const bw = Math.max(2, slot - 2);
            const val = mode === 'cum' ? b.cumulativePct : b.count;
            const y = yOf(val);
            if (kind === 'outcome') {
                ctx.fillStyle = b.max <= 0 ? th.loss : b.min >= 0 ? th.profit : withAlpha(th.profit, 0.7);
            } else {
                ctx.fillStyle = b.min >= series.p95 ? th.loss : withAlpha(th.loss, 0.55);
            }
            ctx.fillRect(x, y, bw, Math.max(0, pad.t + ch - y));
            boxes.push({ x: pad.l + i * slot, w: slot, min: b.min, max: b.max, count: b.count, cum: b.cumulativePct });
        });

        const drawRef = (v: number, lbl: string, color: string, dashed: [number, number]) => {
            const x = Math.max(pad.l, Math.min(pad.l + cw, xVal(v)));
            ctx.save();
            ctx.setLineDash(dashed);
            ctx.strokeStyle = color;
            ctx.lineWidth = lbl === 'Actual' ? 1.5 : 1;
            ctx.beginPath();
            ctx.moveTo(x, pad.t);
            ctx.lineTo(x, pad.t + ch);
            ctx.stroke();
            ctx.restore();
            ctx.fillStyle = color;
            ctx.font = `10px ${th.font}`;
            ctx.textAlign = x > pad.l + cw - 36 ? 'right' : 'left';
            ctx.fillText(lbl, x > pad.l + cw - 36 ? x - 3 : x + 3, lbl === 'Actual' ? pad.t + 9 : pad.t + 2);
        };
        drawRef(series.p5, 'P5', th.fgMuted, [2, 3]);
        drawRef(series.p95, 'P95', th.fgMuted, [2, 3]);
        drawRef(series.actual, 'Actual', kind === 'outcome' ? th.profit : th.loss, [4, 3]);

        ctx.fillStyle = th.fgMuted;
        ctx.textAlign = 'center';
        const ticks = 4;
        for (let i = 0; i <= ticks; i += 1) {
            const v = minEdge + ((maxEdge - minEdge) * i) / ticks;
            ctx.fillText(fmtAxis(v), pad.l + (i / ticks) * cw, h - 6);
        }
    };

    const onMove = (e: MouseEvent) => {
        const mx = e.clientX - canvas.getBoundingClientRect().left;
        const hit = boxes.find((b) => mx >= b.x && mx <= b.x + b.w);
        if (!hit) {
            tip.hide();
            return;
        }
        tip.show(e, [
            { text: `${fmtVal(hit.min)} to ${fmtVal(hit.max)}`, bold: true },
            { text: `${hit.count} runs (${hit.cum.toFixed(1)}% cumulative)`, tone: 'muted' },
        ]);
    };
    const onLeave = () => tip.hide();
    canvas.addEventListener('mousemove', onMove);
    canvas.addEventListener('mouseleave', onLeave);
    const offWatch = watchCanvas(canvas, draw);

    return {
        el: canvas,
        setData(nextSeries, nextMode, nextKind, nextUnit, nextCapital) {
            series = nextSeries;
            mode = nextMode;
            kind = nextKind;
            unit = nextUnit;
            capital = nextCapital;
            draw();
        },
        redraw: draw,
        destroy() {
            offWatch();
            canvas.removeEventListener('mousemove', onMove);
            canvas.removeEventListener('mouseleave', onLeave);
        },
    };
}
