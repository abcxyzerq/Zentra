import '@fontsource-variable/plus-jakarta-sans/wght.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';
import { registerTheme, registeredThemes, resolveTheme, type VelaTheme } from '../../src';
import type { WorkspaceStorage } from '../../src/workspace';
import { css, injectStyles } from '../../src/ui';
import { tauri } from '../lib/tauri';

// The desktop app's look: a registered theme (colors, type, corners, motion tokens) and the host
// stylesheet for what a theme cannot say: the dark frame around the charts, how surfaces enter
// and leave, and how a press feels.

export const DESKTOP_THEME_ID = 'pastel';

export const SANS = "'Plus Jakarta Sans Variable', 'Segoe UI', system-ui, sans-serif";
const MONO = "'IBM Plex Mono', 'Cascadia Mono', Consolas, monospace";

/**
 * A CSS `linear()` easing sampled from a damped spring released at 0 and settling at 1.
 * `bounce` 0 settles without passing its target; higher values pass it further before settling.
 */
export function spring(bounce: number, steps = 32): string {
    const damping = 1 - bounce;
    // The envelope e^(-damping * w * t) is down to a thousandth at t = 1, so the curve ends at rest.
    const w = 6.9 / damping;
    const wd = w * Math.sqrt(Math.max(0, 1 - damping * damping));
    const at = (t: number): number => {
        const decay = Math.exp(-damping * w * t);
        return wd === 0 ? 1 - decay * (1 + w * t) : 1 - decay * (Math.cos(wd * t) + ((damping * w) / wd) * Math.sin(wd * t));
    };
    const points = Array.from({ length: steps + 1 }, (_, i) => (i === steps ? 1 : +at(i / steps).toFixed(4)));
    return `linear(${points.join(', ')})`;
}

/** Settles without overshoot: surfaces sliding to an edge must not show a gap behind them. */
const SMOOTH = spring(0);
/** Passes its target a little: what gives a pop, a release and a thumb their life. */
const BOUNCY = spring(0.35);

/** The frame: the window's title bar, the header, the right rail and the margin around the chart
 *  card. Pure black on a dark theme, the dialogs' surface on a light one, Pastel's mauve on Pastel
 *  (see `installFrameShade`). */
export const FRAME = 'var(--vd-frame, #000)';
/** The frame's picture where it is more than one color, ahead of {@link FRAME} in a `background`.
 *  Its layers are fixed to the window, so each piece of the frame shows its own part of one picture. */
export const FRAME_PAINT = 'var(--vd-frame-paint, none)';
/** Set on the document root after the active workspace's theme: `dark`, `light`, or `tint` for a
 *  light theme framed in a color of its own. */
export const SHADE_ATTR = 'data-vd-shade';
const DARK = `:root:not([${SHADE_ATTR}='light']):not([${SHADE_ATTR}='tint'])`;
const TINT = `:root[${SHADE_ATTR}='tint']`;

export const DESKTOP_THEME: VelaTheme = {
    background: '#fdfcff',
    textColor: '#5d5b6b',
    gridColor: '#efeff4',
    borderColor: '#e4e3ec',
    upColor: '#6fbfa8',
    downColor: '#e0879d',
    fontFamily: SANS,
    ui: {
        accent: '#7173d4',
        tokens: {
            fg: '#3d3b4a',
            'fg-muted': '#6c6a7a',
            'fg-bright': '#1d1b28',
            'surface-elev': '#ffffff',
            'surface-overlay': '#ffffff',
            'surface-sunken': '#ececf0',
            'border-strong': '#d6d5df',
            // A selected tab or chip is an indigo pill with white ink.
            'selected-bg': '#7173d4',
            'selected-fg': '#ffffff',
            'radius-sm': '8px',
            'radius-md': '12px',
            'radius-lg': '20px',
            ease: SMOOTH,
            'dur-fast': '120ms',
            'dur-med': '240ms',
            shadow: '0 16px 40px rgba(24,24,40,0.14), 0 2px 6px rgba(24,24,40,0.06)',
            'shadow-dialog': '0 32px 80px rgba(24,24,40,0.22), 0 2px 8px rgba(24,24,40,0.08)',
            backdrop: 'rgba(28,28,36,0.28)',
        },
        components: {
            switch: { css: { thumb: css`transition-duration: 320ms; transition-timing-function: ${BOUNCY};` } },
        },
    },
};

const svgUrl = (svg: string): string => `url("data:image/svg+xml,${encodeURIComponent(svg.replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" '))}")`;

/** Zentra's mark: a Z written in one stroke of even width with flat ends. Its stroke is heavier
 *  than the artwork's 7 units so the bottom loop stays open at the header's size. */
const ZENTRA_MARK_SVG =
    '<svg viewBox="-4 -4 108 108"><path fill="none" stroke="#000" stroke-width="9" stroke-linecap="butt" stroke-linejoin="round" ' +
    'd="M20 30C17 19 23 7 34 6C50 5 64 9 76 7C82 6 86 5 90 2C74 22 45 58 34 82C30 89 26 95 18 96C8 97 2 92 4 87C6 81 16 79 26 83C34 86 40 94 52 95C70 98 91 95 96 77"/></svg>';
/** Side of the header's mark. */
const BRAND_H = 20;
/** The top bar's left padding, the mark's margins, and the gap between the bar's items. */
const TOPBAR_PAD_LEFT = 4;
const BRAND_LEFT = 10;
const BRAND_GAP = 16;
const TOPBAR_GAP = 4;
/** Where the symbol rests, from the bar's padding. */
const SYMBOL_LEFT = BRAND_LEFT + BRAND_H + BRAND_GAP + TOPBAR_GAP;
/** The desktop layout: the frame holds the header and the right rail, the chart card the rest.
 *  The phone layout keeps the plain shell. */
const SHELL = ".vela-workspace[data-vela-regions]:not([data-layout='mobile'])";

/** Pastel's frame: mauve deepening from gray, with a rose glow under the middle of the header. */
const PASTEL_FRAME = {
    /** Where the frame needs one color (a shadow, a covered strip): the picture by the header. */
    color: '#7c7a86',
    paint: 'radial-gradient(40% 150px at 50% 0, rgb(192 149 156 / .7), rgb(192 149 156 / 0)) fixed, linear-gradient(#7a7884, #9ca2a9) fixed',
    /** In the desktop app the frame is frosted glass over whatever is behind the window, in this mauve. */
    glass: [96, 92, 108, 150] as [number, number, number, number],
    /** The glow left painted on the glass. */
    glassPaint: 'radial-gradient(40% 150px at 50% 0, rgb(192 149 156 / .45), rgb(192 149 156 / 0)) fixed',
};

/** Set on the document root while the window shows its system backdrop through the frame. */
const GLASS_ATTR = 'data-vd-glass';

const FRAME_STYLE = `
:root[${GLASS_ATTR}] { --vd-frame:transparent !important; --vd-frame-paint:${PASTEL_FRAME.glassPaint} !important; }
${SHELL} { background:${FRAME_PAINT} ${FRAME}; padding:0 0 8px 8px; }
${SHELL}::before { content:''; grid-area:2 / 1 / 6 / 3; border-radius:var(--vela-radius-lg); background:var(--vela-bg); }
${SHELL} > .vela-ws-toolbar { margin-top:8px; }
/* Inset from the card's edges on the right and bottom alike, so the charts' corners stay inside its rounded ones. */
${SHELL} > .vela-ws-main { margin:8px 8px 8px 0; }
${SHELL} .vela-dtb { background:transparent !important; border-right-color:transparent !important; }
${SHELL} > .vela-ws-main > .vela-panel { margin:0 0 6px 8px; border:0; border-radius:var(--vela-radius-lg); background:var(--vela-surface-sunken); }
${SHELL} > .vela-ws-main > .vela-panel .vela-panel-header { border-bottom-color:transparent; }
/* The order ticket, the replay account and the backtest are white columns, their cards gray inside them. */
${SHELL} > .vela-ws-main > .vela-panel:has(> .vela-panel-body > :is(.vela-trade, .vra, .zb)) { background:var(--vela-surface-elev); box-shadow:inset 0 0 0 1px var(--vela-border); }
/* Each chart is cut to the active ring's corners, so no square corner shows outside the ring. */
${SHELL} .vela-cell, ${SHELL} .vela-cell::before, ${SHELL} .vela-cell::after { border-radius:var(--vela-radius-md); }
/* On a dark theme every surface the app draws (dialogs, menus, panels) is the frame's black. */
${DARK} { color-scheme:dark; }
:root[${SHADE_ATTR}='light'], ${TINT} { color-scheme:light; }
${DARK} :is([data-vela-theme], .vela-ui-layer) { --vela-surface:#000; }
${DARK} ${SHELL} > .vela-widget-topbar, ${DARK} ${SHELL} > .vela-ws-edge {
    color-scheme:dark;
    --vela-fg:#c4c6ce; --vela-fg-muted:#8a8c96; --vela-fg-bright:#ffffff; --vela-fg-faint:rgba(255,255,255,.3);
    --vela-hover:rgba(255,255,255,.08); --vela-active:rgba(255,255,255,.12); --vela-hover-strong:rgba(255,255,255,.14);
    --vela-border:rgba(255,255,255,.1); --vela-border-soft:transparent; --vela-focus:rgba(255,255,255,.5);
}
/* A tinted frame takes white ink too; its mid tone needs the ink brighter than on black. */
${TINT} ${SHELL} > .vela-widget-topbar, ${TINT} ${SHELL} > .vela-ws-edge {
    color-scheme:dark;
    --vela-fg:rgba(255,255,255,.92); --vela-fg-muted:rgba(255,255,255,.74); --vela-fg-bright:#ffffff; --vela-fg-faint:rgba(255,255,255,.48);
    --vela-hover:rgba(255,255,255,.14); --vela-active:rgba(255,255,255,.2); --vela-hover-strong:rgba(255,255,255,.22);
    --vela-border:rgba(255,255,255,.22); --vela-border-soft:transparent; --vela-focus:rgba(255,255,255,.6);
}
${SHELL} > .vela-widget-topbar { padding:8px 8px 8px ${TOPBAR_PAD_LEFT}px; overflow:auto hidden; scrollbar-width:none; overscroll-behavior-x:contain; }
${SHELL} > .vela-widget-topbar > * { flex-shrink:0; }
/* The equity and the clock stay in view; what does not fit scrolls under them (see installTopbarScroll). */
${SHELL} > .vela-widget-topbar > .vela-topbar-right { position:sticky; right:0; z-index:1; padding-left:8px; background:${FRAME_PAINT} ${FRAME}; }
/* The mark and the symbol stay put too. A sticky offset counts from the bar's padding and ignores
   margins, so each offset is the item's resting spot: the mark's margin, and the mark, its margins
   and the bar's gap before the symbol. The symbol's frame-colored shadow covers the strip under
   the mark, which is see-through around the Z, out to the bar's edge; its hover tint is an image
   over the frame color. */
${SHELL} > .vela-widget-topbar::before { position:sticky; left:${BRAND_LEFT}px; z-index:2; }
${SHELL} > .vela-widget-topbar > .vela-widget-symbol { position:sticky; left:${SYMBOL_LEFT}px; z-index:1; background:${FRAME_PAINT} ${FRAME}; box-shadow:-${SYMBOL_LEFT + TOPBAR_PAD_LEFT}px 0 0 ${FRAME}; }
${SHELL} > .vela-widget-topbar > .vela-widget-symbol:hover { background:linear-gradient(var(--vela-hover), var(--vela-hover)), ${FRAME_PAINT} ${FRAME}; }
/* The rail's first button sits on the top bar's row, level with its alert and screenshot buttons. */
${SHELL} > .vela-ws-edge { padding-top:4px; }
${SHELL} > .vela-widget-topbar::before {
    content:''; flex:none; width:${BRAND_H}px; height:${BRAND_H}px; margin:0 ${BRAND_GAP}px 0 ${BRAND_LEFT}px; background:var(--vela-fg-bright);
    mask:${svgUrl(ZENTRA_MARK_SVG)} center / contain no-repeat;
}
${SHELL} > .vela-widget-topbar button, ${SHELL} .vela-sidebar-btn { border-radius:999px; }
`;

// The class names are the surfaces Vela documents for host animation; a closing one carries
// `data-closing` until the exit below has run. Keyframes move `scale` and `translate`, never
// `transform`, so they compose with whatever a surface positions itself with.
const STYLE = `
.vela-ui, .vela-ui-layer { --vd-mono:${MONO}; --vd-spring:${BOUNCY}; font-variant-numeric:tabular-nums; -webkit-font-smoothing:antialiased; }
@media (prefers-reduced-motion: no-preference) {
    .vela-menu, .vela-popover, .vela-lp { animation:vd-pop 260ms var(--vd-spring) backwards; }
    .vela-dtb-flyout { transform-origin:left top; animation:vd-fly 260ms var(--vd-spring) backwards; }
    .vela-dialog { animation:vd-rise 340ms var(--vd-spring) backwards; }
    .vela-dialog-backdrop, .vela-drawer-backdrop { animation:vd-fade 200ms ease-out backwards; }
    .vela-panel { animation:vd-slide 300ms var(--vela-ease) backwards; }
    .vela-toast[data-open] { animation:vd-toast 380ms var(--vd-spring) backwards; }
    .vela-menu[data-closing], .vela-popover[data-closing], .vela-lp[data-closing], .vela-dtb-flyout[data-closing], .vela-dialog[data-closing] { animation:vd-out 110ms ease-in forwards; }
    .vela-dialog-backdrop[data-closing], .vela-drawer-backdrop[data-closing] { animation:vd-fade-out 140ms ease-in forwards; }
    .vela-panel[data-closing] { animation:vd-slide-out 130ms ease-in forwards; }
}
@keyframes vd-pop { from { opacity:0; scale:.94; translate:0 -6px; } }
@keyframes vd-fly { from { opacity:0; scale:.95; translate:-8px 0; } }
@keyframes vd-rise { from { opacity:0; scale:.96; translate:0 14px; } }
@keyframes vd-slide { from { opacity:0; translate:18px 0; } }
@keyframes vd-toast { from { opacity:0; scale:.94; translate:0 10px; } }
@keyframes vd-fade { from { opacity:0; } }
@keyframes vd-out { to { opacity:0; scale:.98; } }
@keyframes vd-fade-out { to { opacity:0; } }
@keyframes vd-slide-out { to { opacity:0; translate:10px 0; } }
/* The credit fills the corner square under the price axis and right of the time axis; the
   renderer places a host mark on the plot, so its inline position is overridden here. */
.vela-attribution-custom { left:auto !important; right:0 !important; bottom:0 !important; width:var(--vela-scale-gutter, 56px); height:22px; justify-content:center; }
.vd-credit { font-size:11px; font-weight:600; color:var(--vela-fg-muted); text-decoration:none; white-space:nowrap; }
.vd-credit:hover { color:var(--vela-fg); }
.vd-credit > span { opacity:.55; }
.vd-equity { padding:0 6px; font-size:12px; font-weight:600; color:var(--vela-fg); font-variant-numeric:tabular-nums; white-space:nowrap; }
`;

const PRESSABLE = 'button, [role="button"], [role="tab"], [role="menuitem"], [role="option"], [role="switch"]';

/** A press sinks about a pixel and a half per side, whatever the control's size. */
function pressScale(el: Element): number {
    const r = el.getBoundingClientRect();
    return Math.min(0.985, Math.max(0.9, 1 - 3 / Math.max(r.width, r.height, 1)));
}

/** Every pressable control sinks while it is held and springs back on release. Capture phase: a
 *  control that stops its own pointer events still answers. */
function installPressFeedback(doc: Document): void {
    let held: { el: Element; down: Animation; scale: number } | null = null;
    const release = (): void => {
        if (!held) return;
        const { el, down, scale } = held;
        held = null;
        down.cancel();
        el.animate({ scale: [String(scale), '1'] }, { duration: 420, easing: BOUNCY });
    };
    doc.addEventListener(
        'pointerdown',
        (e) => {
            release();
            const el = e.target instanceof Element ? e.target.closest(PRESSABLE) : null;
            if (!el || el.matches(':disabled, [aria-disabled="true"]')) return;
            const scale = pressScale(el);
            held = { el, scale, down: el.animate({ scale: ['1', String(scale)] }, { duration: 90, easing: 'ease-out', fill: 'forwards' }) };
        },
        true,
    );
    doc.addEventListener('pointerup', release, true);
    doc.addEventListener('pointercancel', release, true);
}

/** Register the theme, load its fonts, and install the app's motion. Resolves once the chart can
 *  measure text in the theme's font: a canvas draws in whatever is loaded at that moment. */
export async function installDesktopLook(doc: Document = document): Promise<void> {
    registerTheme({ id: DESKTOP_THEME_ID, label: 'Pastel', theme: DESKTOP_THEME });
    injectStyles('vd-desktop-look', FRAME_STYLE + STYLE, doc);
    if (!doc.defaultView?.matchMedia('(prefers-reduced-motion: reduce)').matches) installPressFeedback(doc);
    await Promise.all([doc.fonts.load(`12px ${SANS}`), doc.fonts.load(`600 12px ${SANS}`), doc.fonts.load(`12px ${MONO}`)]).catch(() => undefined);
}

/** The chart colors and font earlier looks saved into every chart's settings: the dark terminal
 *  look, then the first and the second Pastel palettes. */
const TERMINAL_INKS = new Set([
    ...['#0b0e13', '#8f98a6', '#141920', '#1d232c', '#12b886', '#f0485c'],
    ...['#f4f4f6', '#6e717b', '#e9e9ee', '#dfdfe5', '#2fb383', '#ec6a8c'],
    ...['#eff5fb', '#62707f', '#e0e9f3', '#d2dee9', '#6cc6b8', '#f59db2'],
]);

/** Drop earlier looks' colors and font from the charts a preset saved, so those charts take the
 *  current theme's. A color the user picked that differs from them stays. Returns once the
 *  cleaned preset is written; a preset without them is left alone. */
export async function dropTerminalInks(storage: WorkspaceStorage, key: string): Promise<void> {
    const raw = await storage.get(key);
    if (!raw || ![...TERMINAL_INKS].some((ink) => raw.includes(ink))) return;
    const strip = (v: unknown, inChart: boolean): void => {
        if (!v || typeof v !== 'object') return;
        const o = v as Record<string, unknown>;
        for (const [k, x] of Object.entries(o)) {
            if (inChart && typeof x === 'string' && (TERMINAL_INKS.has(x) || x.includes('IBM Plex Sans'))) delete o[k];
            else strip(x, inChart || k === 'rendererConfig');
        }
    };
    let doc: unknown;
    try {
        doc = JSON.parse(raw);
    } catch {
        return;
    }
    strip(doc, false);
    await storage.set(key, JSON.stringify(doc));
}

/** Name the theme of every saved workspace that predates saving it: the theme whose background
 *  its first chart has. Without it the app opens on its default theme under the colors of the
 *  theme last picked, and picking that default again changes nothing. */
export async function nameSavedThemes(storage: WorkspaceStorage, key: string): Promise<void> {
    const raw = await storage.get(key);
    if (!raw) return;
    let doc: unknown;
    try {
        doc = JSON.parse(raw);
    } catch {
        return;
    }
    const ids = ['dark', 'light', ...registeredThemes().map((t) => t.id)];
    let named = false;
    const name = (v: unknown): void => {
        const o = v as { theme?: unknown; charts?: Array<{ rendererConfig?: { layout?: { background?: unknown } } }> } | null;
        if (!o || typeof o !== 'object' || o.theme !== undefined || !Array.isArray(o.charts)) return;
        const bg = o.charts[0]?.rendererConfig?.layout?.background;
        const id = typeof bg === 'string' ? ids.find((i) => resolveTheme(i).background.toLowerCase() === bg.toLowerCase()) : undefined;
        if (!id) return;
        o.theme = id;
        named = true;
    };
    name(doc);
    for (const p of (doc as { presets?: Array<{ state?: unknown }> }).presets ?? []) name(p?.state);
    if (named) await storage.set(key, JSON.stringify(doc));
}

/**
 * The header's right end (the equity and the clock) always shows: while the bar is too narrow for
 * everything, the rest scrolls under it, by the mouse wheel over the bar.
 */
export function installTopbarScroll(shell: HTMLElement): void {
    const bar = shell.querySelector<HTMLElement>(':scope > .vela-widget-topbar');
    bar?.addEventListener(
        'wheel',
        (e) => {
            if (bar.scrollWidth <= bar.clientWidth) return;
            const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
            if (!delta) return;
            e.preventDefault();
            bar.scrollLeft += e.deltaMode === WheelEvent.DOM_DELTA_LINE ? delta * 16 : delta;
        },
        { passive: false },
    );
    if (!bar) return;
    // A see-through frame cannot hide what scrolls under the items that stay put, so each scrolling
    // item is cut where it passes under them. The cut leaves room above and below for its menus.
    const clip = (): void => {
        const sym = bar.querySelector<HTMLElement>(':scope > .vela-widget-symbol');
        const end = bar.querySelector<HTMLElement>(':scope > .vela-topbar-right');
        const lo = sym?.getBoundingClientRect().right ?? -Infinity;
        const hi = end?.getBoundingClientRect().left ?? Infinity;
        for (const item of bar.children as HTMLCollectionOf<HTMLElement>) {
            if (item === sym || item === end) continue;
            const r = item.getBoundingClientRect();
            const left = Math.max(0, lo - r.left);
            const right = Math.max(0, r.right - hi);
            item.style.clipPath = left || right ? `inset(-100vh ${right}px -100vh ${left}px)` : '';
        }
    };
    bar.addEventListener('scroll', clip, { passive: true });
    const sizes = new ResizeObserver(clip);
    const watch = (): void => {
        sizes.disconnect();
        sizes.observe(bar);
        for (const item of bar.children) sizes.observe(item);
    };
    new MutationObserver(watch).observe(bar, { childList: true });
    watch();
}

/**
 * Keep the frame's shade on the document root after `shell`'s theme: black on a dark theme, the
 * theme's surface (the dialogs' color) on a light one, and Pastel's own picture on Pastel. Only the
 * workspace on the front tab writes it.
 */
export function installFrameShade(shell: HTMLElement): void {
    const root = shell.ownerDocument.documentElement;
    const stage = shell.closest<HTMLElement>('.vd-stage-host');
    const sync = (): void => {
        if (stage && !stage.hasAttribute('data-active')) return;
        // The card behind the charts is painted in the theme's chart background; the phone layout
        // has no card and paints the shell itself in it.
        const rgba = (color: string): number[] => (color.match(/\d+(\.\d+)?/g) ?? []).map(Number);
        const card = rgba(getComputedStyle(shell, '::before').backgroundColor);
        const [r = 0, g = 0, b = 0] = (card[3] ?? 1) > 0 ? card : rgba(getComputedStyle(shell).backgroundColor);
        // Pastel is known by its card: the theme's chart background.
        const pastel = [1, 3, 5].every((at, i) => parseInt(DESKTOP_THEME.background.slice(at, at + 2), 16) === [r, g, b][i]);
        const dark = 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
        const shellStyle = getComputedStyle(shell);
        root.setAttribute(SHADE_ATTR, pastel ? 'tint' : dark ? 'dark' : 'light');
        root.style.setProperty('--vd-frame', pastel ? PASTEL_FRAME.color : dark ? '#000' : shellStyle.getPropertyValue('--vela-surface').trim() || '#fff');
        const up = shellStyle.getPropertyValue('--vela-up').trim();
        const down = shellStyle.getPropertyValue('--vela-down').trim();
        if (up) root.style.setProperty('--vd-up', up);
        else root.style.removeProperty('--vd-up');
        if (down) root.style.setProperty('--vd-down', down);
        else root.style.removeProperty('--vd-down');
        if (pastel) root.style.setProperty('--vd-frame-paint', PASTEL_FRAME.paint);
        else root.style.removeProperty('--vd-frame-paint');
        setGlass(root, pastel);
    };
    new MutationObserver(sync).observe(shell, { attributes: true, attributeFilter: ['data-vela-theme', 'data-layout'] });
    if (stage) new MutationObserver(sync).observe(stage, { attributes: true, attributeFilter: ['data-active'] });
    sync();
}

const glassOn = new WeakMap<HTMLElement, boolean>();

/**
 * Turn the window's acrylic backdrop on or off. The frame turns clear only once the window has
 * it, so a browser, a pop-out (which may not set it) or an older Windows keep the painted frame.
 */
function setGlass(root: HTMLElement, on: boolean): void {
    if (glassOn.get(root) === on) return;
    glassOn.set(root, on);
    const win = tauri()?.window?.getCurrentWindow();
    if (!on) {
        root.removeAttribute(GLASS_ATTR);
        void win?.clearEffects().catch(() => {});
        return;
    }
    win?.setEffects({ effects: ['acrylic'], color: PASTEL_FRAME.glass }).then(
        () => {
            if (glassOn.get(root)) root.setAttribute(GLASS_ATTR, '');
        },
        () => {},
    );
}

