import '@fontsource-variable/plus-jakarta-sans/wght.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';
import { registerTheme, registeredThemes, resolveTheme, type VelaTheme } from '../../src';
import type { WorkspaceStorage } from '../../src/workspace';
import { css, injectStyles } from '../../src/ui';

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

/** The frame: the header, the right rail and the margin around the chart card. */
export const FRAME = '#111113';

export const DESKTOP_THEME: VelaTheme = {
    background: '#eff5fb',
    textColor: '#62707f',
    gridColor: '#e0e9f3',
    borderColor: '#d2dee9',
    upColor: '#6cc6b8',
    downColor: '#f59db2',
    fontFamily: SANS,
    ui: {
        accent: '#7b5cd6',
        tokens: {
            fg: '#26303b',
            'fg-muted': '#6b7886',
            'fg-bright': '#0d141b',
            'surface-elev': '#ffffff',
            'surface-overlay': '#ffffff',
            'surface-sunken': '#e3ecf5',
            'border-strong': '#c9d6e3',
            // A selected tab or chip is a black pill with white ink.
            'selected-bg': '#141416',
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
/** The header's bulge into the chart card, as deep as `NOTCH_H` and as wide as the button it sits
 *  under plus `NOTCH_SPREAD` on each side. */
const NOTCH_H = 12;
const NOTCH_SPREAD = 24;
/** The width a notch is drawn at; `scale` stretches it to its button. The outline is proportional
 *  to the width, so a stretched notch is the notch drawn at that width. */
const NOTCH_BASE_W = 100;

/** The bulge's outline at width `w`: a bell curve, two S-curves that leave the header flat and meet
 *  flat at the bottom. One path, so nothing seams inside it. */
function notchMask(w: number): string {
    const h = NOTCH_H;
    const d = `M0 0C${w * 0.28} 0 ${w * 0.22} ${h} ${w * 0.5} ${h}C${w * 0.78} ${h} ${w * 0.72} 0 ${w} 0Z`;
    return svgUrl(`<svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><path d="${d}"/></svg>`);
}

/** The desktop layout: the frame holds the header and the right rail, the chart card the rest.
 *  The phone layout keeps the plain shell. */
const SHELL = ".vela-workspace[data-vela-regions]:not([data-layout='mobile'])";

const FRAME_STYLE = `
${SHELL} { background:${FRAME}; padding:0 0 8px 8px; }
${SHELL}::before { content:''; grid-area:2 / 1 / 6 / 3; border-radius:var(--vela-radius-lg); background:var(--vela-bg); }
${SHELL} > .vela-ws-toolbar { margin-top:${NOTCH_H + 4}px; }
/* Inset from the card's edges on the right and bottom alike, so the charts' corners stay inside its rounded ones. */
${SHELL} > .vela-ws-main { margin:${NOTCH_H + 4}px 8px 8px 0; }
${SHELL} .vela-dtb { background:transparent !important; border-right-color:transparent !important; }
${SHELL} > .vela-ws-main > .vela-panel { margin:0 0 6px 8px; border:0; border-radius:var(--vela-radius-lg); background:var(--vela-surface-sunken); }
${SHELL} > .vela-ws-main > .vela-panel .vela-panel-header { border-bottom-color:transparent; }
${SHELL} .vela-cell[data-active='1']::after { border-radius:var(--vela-radius-md); }
${SHELL} > .vela-widget-topbar, ${SHELL} > .vela-ws-edge {
    color-scheme:dark;
    --vela-fg:#c4c6ce; --vela-fg-muted:#8a8c96; --vela-fg-bright:#ffffff; --vela-fg-faint:rgba(255,255,255,.3);
    --vela-hover:rgba(255,255,255,.08); --vela-active:rgba(255,255,255,.12); --vela-hover-strong:rgba(255,255,255,.14);
    --vela-border:rgba(255,255,255,.1); --vela-border-soft:transparent; --vela-focus:rgba(255,255,255,.5);
}
${SHELL} > .vela-widget-topbar { padding:8px 8px 8px 4px; }
/* The rail's first button sits on the top bar's row, level with its alert and screenshot buttons. */
${SHELL} > .vela-ws-edge { padding-top:4px; }
${SHELL} > .vela-widget-topbar::before {
    content:''; flex:none; width:${BRAND_H}px; height:${BRAND_H}px; margin:0 16px 0 10px; background:#fff;
    mask:${svgUrl(ZENTRA_MARK_SVG)} center / contain no-repeat;
}
${SHELL} > .vela-widget-topbar button, ${SHELL} .vela-sidebar-btn { border-radius:999px; }
/* Moved and sized by translate and scale alone: the compositor runs those transitions, so a notch
   glides whole while opening a replay or loading a timeframe keeps the page busy. */
${SHELL}::after, ${SHELL} > .vd-notch-replay {
    position:absolute; left:0; top:0; z-index:1; pointer-events:none;
    width:${NOTCH_BASE_W}px; height:${NOTCH_H}px; transform-origin:0 0;
    background:${FRAME}; mask:${notchMask(NOTCH_BASE_W)} 0 0 / 100% 100% no-repeat;
}
${SHELL}::after { content:''; translate:var(--vd-notch-x, 0px) var(--vd-notch-y, 0px); scale:var(--vd-notch-s, 0) 1; }
/* The replay's notch: it lies on the timeframe's notch, hidden in it, until a replay opens. */
${SHELL} > .vd-notch-replay { translate:var(--vd-notch2-x, 0px) var(--vd-notch2-y, 0px); scale:var(--vd-notch2-s, 0) 1; }
@media (prefers-reduced-motion: no-preference) {
    ${SHELL}::after, ${SHELL} > .vd-notch-replay { transition:translate 460ms var(--vd-spring), scale 460ms var(--vd-spring); }
}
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
 *  look, then the first Pastel palette. */
const TERMINAL_INKS = new Set([
    ...['#0b0e13', '#8f98a6', '#141920', '#1d232c', '#12b886', '#f0485c'],
    ...['#f4f4f6', '#6e717b', '#e9e9ee', '#dfdfe5', '#2fb383', '#ec6a8c'],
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

/** How long the notch waits after a header menu closes before it goes back to rest: a click from
 *  one open menu to another closes the first before the second opens. */
const NOTCH_REST_DELAY_MS = 160;

/** Set on the workspace root while its replay strip is open. */
export const REPLAYING_ATTR = 'data-desktop-replay';

interface NotchSpot {
    w: number;
    x: number;
    y: number;
}

/**
 * Keep the header's right end inside the bar: while its content is wider than the bar, the equity
 * goes first, then the clock. Returns the check, for content that grows without the bar resizing.
 */
export function installTopbarFit(shell: HTMLElement): () => void {
    const bar = shell.querySelector<HTMLElement>(':scope > .vela-widget-topbar');
    if (!bar) return () => undefined;
    const fit = (): void => {
        const parts = [bar.querySelector<HTMLElement>('.vd-equity'), bar.querySelector<HTMLElement>('.vela-bb-tz')];
        for (const part of parts) if (part) part.style.display = '';
        for (const part of parts) {
            if (bar.scrollWidth <= bar.clientWidth) break;
            if (part) part.style.display = 'none';
        }
    };
    new ResizeObserver(fit).observe(bar);
    return fit;
}

/** The header's notch rests under the chart's timeframe (its chip, or the timeframe button when
 *  no favorite is starred) and moves under a header menu's button while that menu is open.
 *  While a replay is open a second notch splits from it and sits under the Replay button; when
 *  the replay closes it slides back into the first and the two are one again. */
export function installNotch(shell: HTMLElement): void {
    const bar = shell.querySelector<HTMLElement>(':scope > .vela-widget-topbar');
    if (!bar) return;
    const twin = document.createElement('div');
    twin.className = 'vd-notch-replay';
    twin.setAttribute('aria-hidden', 'true');
    shell.append(twin);
    let menuOpen = false;
    let restTimer = 0;
    let spot: NotchSpot | null = null;
    const spotOf = (at: HTMLElement): NotchSpot => {
        const box = shell.getBoundingClientRect();
        const r = at.getBoundingClientRect();
        const w = Math.round(r.width + 2 * NOTCH_SPREAD);
        return { w, x: r.left + r.width / 2 - w / 2 - box.left, y: bar.getBoundingClientRect().bottom - box.top };
    };
    const put = (name: string, at: NotchSpot): void => {
        shell.style.setProperty(`--${name}-s`, String(at.w / NOTCH_BASE_W));
        shell.style.setProperty(`--${name}-x`, `${at.x}px`);
        shell.style.setProperty(`--${name}-y`, `${at.y}px`);
    };
    const move = (at: HTMLElement): void => {
        spot = spotOf(at);
        put('vd-notch', spot);
    };
    // Split: from the first notch's spot it slides under Replay. Merge: back onto wherever the first one is.
    const placeTwin = (): void => {
        const replay = shell.hasAttribute(REPLAYING_ATTR) ? bar.querySelector<HTMLElement>('[data-action-id="desktop.replay"]') : null;
        const at = replay ? spotOf(replay) : spot;
        if (at) put('vd-notch2', at);
    };
    // A header menu opens flush under the bar and would hide the notch's far side, leaving only
    // its near shoulder in view: drop the menu below the notch so the notch shows whole.
    const clearMenu = (trigger: HTMLElement): void => {
        const id = trigger.getAttribute('aria-controls');
        const menu = (id ? document.getElementById(id) : null) ?? (trigger.id === 'vela-topbar-layout' ? document.querySelector<HTMLElement>('.vela-lp') : null);
        if (!menu) return;
        menu.style.marginTop = '';
        // The positioner, not the menu: the menu's own entry animation moves it.
        const top = (menu.parentElement ?? menu).getBoundingClientRect().top;
        const overlap = bar.getBoundingClientRect().bottom + NOTCH_H + 2 - top;
        if (overlap > 0) menu.style.marginTop = `${overlap}px`;
    };
    const placeFirst = (): void => {
        clearTimeout(restTimer);
        const open = bar.querySelector<HTMLElement>('[aria-expanded="true"]');
        if (open) {
            menuOpen = true;
            move(open);
            // The menu is positioned in the frame after it opens.
            requestAnimationFrame(() => requestAnimationFrame(() => clearMenu(open)));
            return;
        }
        if (menuOpen) {
            restTimer = window.setTimeout(() => {
                menuOpen = false;
                place();
            }, NOTCH_REST_DELAY_MS);
            return;
        }
        const at = bar.querySelector<HTMLElement>(".vela-widget-tf[data-current='1'], .vela-widget-tf-caret[data-solo='1']") ?? bar.querySelector<HTMLElement>('.vela-widget-symbol');
        if (at) move(at);
    };
    const place = (): void => {
        placeFirst();
        placeTwin();
    };
    // The timeframe chips are rebuilt when the timeframe or the favorites change.
    new MutationObserver(place).observe(bar, { subtree: true, childList: true, attributes: true, attributeFilter: ['aria-expanded', 'data-current'] });
    new MutationObserver(place).observe(shell, { attributes: true, attributeFilter: [REPLAYING_ATTR] });
    new ResizeObserver(place).observe(bar);
    place();
}
