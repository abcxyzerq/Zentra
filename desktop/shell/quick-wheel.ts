import type { VelaWorkspace } from '../../src/workspace';
import { drawingTypes } from '../../src/core/drawings';
import { iconMarkup } from '../../src/core/icons';
import { favoriteTimeframeChips, timeframeLabel } from '../../src/widget/timeframe';
import { injectStyles } from '../../src/ui';
import { registerSettingsSection, registerWidgetAttachment } from '../../src/plugin';
import { attrs, el } from '../lib/dom';
import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';

// The quick wheel: hold Alt alone over a chart and a ring of the starred drawing tools opens
// around the pointer. Move toward a tool and let go of Alt to arm it; letting go anywhere else
// closes it. While Alt is held, a click picks a tool, and a click on the center switches the ring
// to the starred timeframes and back. The user picks the wheel or the floating favorites bar.

/** How the starred drawing tools show: the wheel under Alt, or the floating bar over the chart. */
export type FavoritesMode = 'wheel' | 'bar';
const MODE_KEY = 'vela-desktop-favorites-mode';
const modeChanged = createEmitter<[FavoritesMode]>();
let mode: FavoritesMode | null = null;
export const favoritesMode = {
    get(): FavoritesMode {
        return (mode ??= readJson(MODE_KEY) === 'bar' ? 'bar' : 'wheel');
    },
    set(next: FavoritesMode): void {
        if (next === favoritesMode.get()) return;
        mode = next;
        writeJson(MODE_KEY, next);
        modeChanged.emit(next);
    },
    on: modeChanged.on,
};
// Another window (a pop-out, or the main one) picked: follow it.
if (typeof addEventListener === 'function') {
    addEventListener('storage', (e) => {
        if (e.key !== MODE_KEY) return;
        mode = null;
        modeChanged.emit(favoritesMode.get());
    });
}

/** The choice in the chart settings' Advanced tab. */
export function registerFavoritesSetting(): () => void {
    return registerSettingsSection({
        id: 'desktop.favorites',
        title: 'Favorite drawing tools',
        placement: 'advanced',
        rows: () => [
            {
                kind: 'select',
                label: 'Show favorites as',
                id: 'mode',
                options: [
                    ['wheel', 'Alt wheel'],
                    ['bar', 'Floating bar'],
                ],
                get: () => favoritesMode.get(),
                set: (v) => favoritesMode.set(v === 'bar' ? 'bar' : 'wheel'),
            },
        ],
    });
}

/** How long Alt is held alone before the wheel opens: a quicker Alt+key chord never opens it. */
const HOLD_MS = 180;
const R_OUT = 150;
/** Where the slices start: a gap around the center disc. */
const R_RING = 62;
const R_CENTER = 54;
const MAX_SLICES = 12;
/** What the rings hold before anything is starred. */
const DEFAULT_TOOLS = ['trendline', 'hline', 'vline', 'ray', 'box', 'fibretracement', 'parallelchannel', 'text', 'freehand'];
const DEFAULT_TIMEFRAMES = ['1', '5', '15', '60', '240', 'D'];

export interface WheelItem {
    id: string;
    label: string;
    icon: string;
    current: boolean;
    run(): void;
}

/**
 * The slice under a pointer offset (dx, dy) from the wheel's center, or -1 inside the center disc.
 * Slices run clockwise from the top, the first one centered on it. Any distance past the disc
 * counts: the wheel reads the direction, so a quick flick picks a slice without reaching it.
 */
export function sliceAt(dx: number, dy: number, count: number, centerR = R_CENTER): number {
    if (count < 1 || Math.hypot(dx, dy) < centerR) return -1;
    const deg = ((Math.atan2(dx, -dy) * 180) / Math.PI + 360) % 360;
    const step = 360 / count;
    return Math.floor(((deg + step / 2) % 360) / step) % count;
}

/** The starred tools, or a starter set, with the cursor at the bottom of the ring. */
export function toolItems(ws: VelaWorkspace): WheelItem[] {
    const types = new Map(drawingTypes().map((t) => [t.type as string, t]));
    const drawings = ws.active.chart.drawings;
    const starred = drawings.favorites().filter((t) => types.has(t));
    const ids = (starred.length ? starred : DEFAULT_TOOLS.filter((t) => types.has(t))).slice(0, MAX_SLICES - 1);
    const armed = drawings.getTool();
    const items: WheelItem[] = ids.map((id) => {
        const meta = types.get(id)!;
        return { id, label: meta.label, icon: meta.icon, current: armed === id, run: () => void ws.active.chart.drawings.setTool(id as never) };
    });
    const cursor: WheelItem = { id: 'cursor', label: 'Cursor', icon: iconMarkup('cursor') ?? '', current: armed == null, run: () => void ws.active.chart.drawings.setTool(null) };
    items.splice(Math.ceil(items.length / 2), 0, cursor);
    return items;
}

/** The starred timeframes in duration order, or a starter set. */
export function timeframeItems(ws: VelaWorkspace): WheelItem[] {
    const starred = ws.getState().timeframeFavorites ?? [];
    const list = favoriteTimeframeChips(starred.length ? starred : DEFAULT_TIMEFRAMES).slice(0, MAX_SLICES);
    const now = ws.active.timeframe;
    return list.map((tf) => ({ id: tf, label: timeframeLabel(tf), icon: '', current: tf === now, run: () => ws.context().setTimeframe(tf) }));
}

const STYLE = `
.vd-wheel-layer { position:fixed; inset:0; z-index:60; }
.vd-wheel { position:absolute; width:${R_OUT * 2}px; height:${R_OUT * 2}px; margin:-${R_OUT}px 0 0 -${R_OUT}px; color:var(--vela-fg); font-size:12px; line-height:1.2; user-select:none; }
@media (prefers-reduced-motion: no-preference) { .vd-wheel { animation:vd-wheel-in 140ms ease-out backwards; } }
@keyframes vd-wheel-in { from { opacity:0; scale:.9; } }
.vd-wheel svg { position:absolute; inset:0; overflow:visible; }
.vd-wheel-slice { fill:var(--vela-surface-overlay, var(--vela-surface)); stroke:var(--vela-border-strong, var(--vela-border)); stroke-width:1; transition:fill 90ms ease; }
.vd-wheel-slice[data-hot] { fill:color-mix(in srgb, var(--vela-accent) 22%, var(--vela-surface-overlay, var(--vela-surface))); }
.vd-wheel-item { position:absolute; width:76px; margin-left:-38px; display:flex; flex-direction:column; align-items:center; pointer-events:none; transform:translateY(-50%); }
.vd-wheel-item svg { position:static; width:24px; height:24px; stroke-width:1; }
.vd-wheel-item span { max-width:100%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.vd-wheel-item[data-current] { color:var(--vela-accent); }
.vd-wheel-item[data-tf] span { font-size:15px; font-weight:700; }
.vd-wheel-center { fill:color-mix(in srgb, var(--vela-accent) 26%, var(--vela-surface-overlay, var(--vela-surface))); stroke:var(--vela-accent); stroke-width:1.5; transition:fill 90ms ease; }
.vd-wheel[data-center-hot] .vd-wheel-center { fill:color-mix(in srgb, var(--vela-accent) 40%, var(--vela-surface-overlay, var(--vela-surface))); }
.vd-wheel-hub { position:absolute; left:50%; top:50%; width:${R_CENTER * 2 - 12}px; translate:-50% -50%; display:flex; flex-direction:column; align-items:center; gap:4px; text-align:center; pointer-events:none; }
.vd-wheel-hub kbd { font-family:inherit; font-size:9px; font-weight:700; line-height:1; letter-spacing:.06em; padding:3px 5px; border-radius:4px; border:1px solid currentColor; opacity:.8; }
.vd-wheel-hub b { max-width:100%; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:12px; }
/* The wheel replaces the floating bar. */
.vela-workspace[data-vd-favorites='wheel'] .vela-favbar { display:none !important; }
.vd-wheel-hub small { font-size:10px; opacity:.7; }
`;

const sector = (a0: number, a1: number, r0: number, r1: number): string => {
    const p = (r: number, a: number): string => {
        const rad = ((a - 90) * Math.PI) / 180;
        return `${(R_OUT + r * Math.cos(rad)).toFixed(2)} ${(R_OUT + r * Math.sin(rad)).toFixed(2)}`;
    };
    const large = a1 - a0 > 180 ? 1 : 0;
    return `M${p(r0, a0)}L${p(r1, a0)}A${r1} ${r1} 0 ${large} 1 ${p(r1, a1)}L${p(r0, a1)}A${r0} ${r0} 0 ${large} 0 ${p(r0, a0)}Z`;
};

/** Each workspace's wheel teardown, run when the workspace goes (a tab closes): its window listeners hold the workspace. */
const teardowns = new Map<Element, () => void>();
registerWidgetAttachment({ id: 'desktop.quick-wheel', mount: (ctx) => () => teardowns.get(ctx.host)?.() });

/** The wheel for one workspace. It answers only while its tab is in front. */
export function installQuickWheel(ws: VelaWorkspace): () => void {
    injectStyles('vd-wheel-style', STYLE);
    const doc = ws.root.ownerDocument;
    const win = doc.defaultView!;
    let pointer: { x: number; y: number; over: boolean } = { x: 0, y: 0, over: false };
    let timer = 0;
    /** Alt went down alone and nothing else was pressed since. */
    let clean = false;
    let open: { layer: HTMLElement; wheel: HTMLElement; mode: 'tools' | 'timeframes'; items: WheelItem[]; hot: number; cx: number; cy: number } | null = null;

    const inFront = (): boolean => ws.root.isConnected && !ws.root.closest('[inert]');
    const typing = (): boolean => {
        const a = doc.activeElement as HTMLElement | null;
        return !!a && (a.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName));
    };

    const close = (): void => {
        open?.layer.remove();
        open = null;
    };

    const render = (): void => {
        if (!open) return;
        const { wheel, items, mode } = open;
        const step = 360 / Math.max(1, items.length);
        const ns = 'http://www.w3.org/2000/svg';
        const svg = doc.createElementNS(ns, 'svg');
        svg.setAttribute('viewBox', `0 0 ${R_OUT * 2} ${R_OUT * 2}`);
        const labels: HTMLElement[] = [];
        items.forEach((item, i) => {
            const mid = i * step;
            const path = doc.createElementNS(ns, 'path');
            path.setAttribute('class', 'vd-wheel-slice');
            path.setAttribute('d', sector(mid - step / 2, mid + step / 2, R_RING, R_OUT));
            path.dataset.i = String(i);
            svg.append(path);
            const r = (R_RING + R_OUT) / 2;
            const rad = ((mid - 90) * Math.PI) / 180;
            const label = el('div', 'vd-wheel-item');
            label.style.left = `${R_OUT + r * Math.cos(rad)}px`;
            label.style.top = `${R_OUT + r * Math.sin(rad)}px`;
            if (item.current) label.dataset.current = '';
            if (mode === 'timeframes') label.dataset.tf = '';
            if (item.icon) label.innerHTML = item.icon;
            else label.append(el('span', { textContent: item.label }));
            labels.push(label);
        });
        const center = doc.createElementNS(ns, 'circle');
        center.setAttribute('class', 'vd-wheel-center');
        center.setAttribute('cx', String(R_OUT));
        center.setAttribute('cy', String(R_OUT));
        center.setAttribute('r', String(R_CENTER));
        svg.append(center);
        const hub = el('div', 'vd-wheel-hub', el('kbd', { textContent: 'ALT' }), el('b', { textContent: 'Move to choose' }), el('small', { textContent: mode === 'tools' ? 'Click for timeframes' : 'Click for drawings' }));
        hub.querySelector('b')!.dataset.idle = 'Move to choose';
        wheel.replaceChildren(svg, ...labels, hub);
        open.hot = -2;
        highlight(pointer.x, pointer.y);
    };

    const highlight = (x: number, y: number): void => {
        if (!open) return;
        const i = sliceAt(x - open.cx, y - open.cy, open.items.length);
        if (i === open.hot) return;
        open.hot = i;
        for (const path of open.wheel.querySelectorAll<SVGPathElement>('.vd-wheel-slice')) path.toggleAttribute('data-hot', Number(path.dataset.i) === i);
        open.wheel.toggleAttribute('data-center-hot', i === -1);
        const name = open.wheel.querySelector<HTMLElement>('.vd-wheel-hub b');
        if (name) name.textContent = open.items[i]?.label ?? name.dataset.idle ?? '';
    };

    const choose = (): boolean => {
        if (!open || open.hot < 0) return false;
        const item = open.items[open.hot];
        close();
        item?.run();
        return true;
    };

    const show = (): void => {
        if (open || !inFront() || favoritesMode.get() !== 'wheel') return;
        const box = ws.root.getBoundingClientRect();
        const at = pointer.over ? pointer : { x: box.left + box.width / 2, y: box.top + box.height / 2, over: false };
        const cx = Math.min(Math.max(at.x, R_OUT + 4), win.innerWidth - R_OUT - 4);
        const cy = Math.min(Math.max(at.y, R_OUT + 4), win.innerHeight - R_OUT - 4);
        const layer = attrs(el('div', 'vd-wheel-layer'), { role: 'dialog', 'aria-label': 'Quick picks' });
        const wheel = el('div', 'vd-wheel');
        wheel.style.left = `${cx}px`;
        wheel.style.top = `${cy}px`;
        layer.append(wheel);
        layer.addEventListener('pointerdown', (e) => {
            e.preventDefault();
            e.stopPropagation();
            if (!open) return;
            highlight(e.clientX, e.clientY);
            const d = Math.hypot(e.clientX - open.cx, e.clientY - open.cy);
            if (d > R_OUT + 24) return close();
            if (open.hot === -1) {
                open.mode = open.mode === 'tools' ? 'timeframes' : 'tools';
                open.items = open.mode === 'tools' ? toolItems(ws) : timeframeItems(ws);
                return render();
            }
            choose();
        });
        layer.addEventListener('contextmenu', (e) => {
            e.preventDefault();
            close();
        });
        // Inside the workspace's root, so the theme's colors reach it.
        ws.root.append(layer);
        open = { layer, wheel, mode: 'tools', items: toolItems(ws), hot: -2, cx, cy };
        render();
    };

    const cancelHold = (): void => {
        win.clearTimeout(timer);
        timer = 0;
    };

    const onKeyDown = (e: KeyboardEvent): void => {
        if (!ws.root.isConnected) return dispose();
        if (e.key === 'Escape' && open) {
            e.preventDefault();
            e.stopPropagation();
            return close();
        }
        if (e.key !== 'Alt') {
            clean = false;
            cancelHold();
            return;
        }
        // Alt alone would move focus to a menu bar in some shells.
        e.preventDefault();
        if (e.repeat || e.ctrlKey || e.shiftKey || e.metaKey || !inFront() || typing()) return;
        clean = true;
        cancelHold();
        timer = win.setTimeout(() => {
            timer = 0;
            if (clean) show();
        }, HOLD_MS);
    };
    const onKeyUp = (e: KeyboardEvent): void => {
        if (e.key !== 'Alt') return;
        e.preventDefault();
        cancelHold();
        clean = false;
        // Let go over a slice: that is the pick. Anywhere else the wheel just closes.
        if (open && !choose()) close();
    };
    const onMove = (e: PointerEvent): void => {
        pointer = { x: e.clientX, y: e.clientY, over: e.target instanceof Node && ws.root.contains(e.target) };
        highlight(e.clientX, e.clientY);
    };
    const onPress = (): void => {
        clean = false;
        cancelHold();
    };
    const onBlur = (): void => {
        clean = false;
        cancelHold();
        close();
    };

    const showMode = (m: FavoritesMode): void => {
        ws.root.dataset.vdFavorites = m;
        if (m !== 'wheel') close();
    };
    showMode(favoritesMode.get());
    const offMode = favoritesMode.on(showMode);

    win.addEventListener('keydown', onKeyDown, true);
    win.addEventListener('keyup', onKeyUp, true);
    win.addEventListener('pointermove', onMove, true);
    win.addEventListener('pointerdown', onPress, true);
    win.addEventListener('blur', onBlur);

    let disposed = false;
    function dispose(): void {
        if (disposed) return;
        disposed = true;
        cancelHold();
        close();
        offMode();
        win.removeEventListener('keydown', onKeyDown, true);
        win.removeEventListener('keyup', onKeyUp, true);
        win.removeEventListener('pointermove', onMove, true);
        win.removeEventListener('pointerdown', onPress, true);
        win.removeEventListener('blur', onBlur);
        teardowns.delete(ws.root);
    }
    teardowns.set(ws.root, dispose);
    return dispose;
}
