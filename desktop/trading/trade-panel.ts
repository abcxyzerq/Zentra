import { registerIcon, registerSidePanel } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { orderTypeFor, positionSize, type Mt5OrderType, type Mt5Snapshot, type Mt5SymbolSpec, type SizingMode, type SizingResult } from '../../src/data/providers/mt5';
import { chartSymbol, tradeNotice, type TradeFeed } from './trade-feed';
import type { ToastNotice } from '../../src/plugin';
import type { TradeRouter } from './trade-route';
import { DEFAULT_GUARDS, type GuardSettings, type TradeGuard } from './guard';
import { symbolCurrencies } from './news';
import { kindFor, mirrorExit, pendingSeed, ticket as ticketLines, type TicketEdit, type TicketView } from './ticket';
import { injectStyles } from '../../src/ui';
import { formatPrice, money } from '../lib/format';
import { el } from '../lib/dom';
import { createSelect } from '@luxalgo/vela-ui/select';
import { readJson, writeJson } from '../lib/storage';

/** The Trade panel's id in the side-panel dock. */
export const TRADE_PANEL_ID = 'desktop.trade';

/** How long an armed (first-clicked) button waits for its confirming click. */
const CONFIRM_MS = 5_000;
/** How long a sent order's result stays on the button. */
const RESULT_MS = 1_600;

const SIZING: Record<SizingMode, { label: string; presets: number[]; initial: number }> = {
    'risk-percent': { label: 'Risk % of balance', presets: [0.5, 1, 2, 3], initial: 1 },
    'risk-money': { label: 'Risk amount', presets: [10, 25, 50, 100], initial: 50 },
    lots: { label: 'Lots', presets: [0.01, 0.1, 0.5, 1], initial: 0.1 },
};

/** The sizing the user last set, per mode: a one-click ticket and the next start size by it. */
const SIZING_KEY = 'vela-desktop-trade-sizing';

export function loadSizing(): { mode: SizingMode; values: Record<SizingMode, number> } {
    const values: Record<SizingMode, number> = { 'risk-percent': SIZING['risk-percent'].initial, 'risk-money': SIZING['risk-money'].initial, lots: SIZING.lots.initial };
    let mode: SizingMode = 'risk-percent';
    const raw = readJson(SIZING_KEY) as { mode?: unknown; values?: Record<string, unknown> } | null;
    if (raw && typeof raw.mode === 'string' && raw.mode in SIZING) mode = raw.mode as SizingMode;
    for (const m of Object.keys(values) as SizingMode[]) {
        const v = raw?.values?.[m];
        if (typeof v === 'number' && v > 0 && Number.isFinite(v)) values[m] = v;
    }
    return { mode, values };
}

function saveSizing(mode: SizingMode, values: Record<SizingMode, number>): void {
    writeJson(SIZING_KEY, { mode, values: Object.fromEntries(Object.entries(values).filter(([, v]) => v > 0)) });
}

const STYLE = `
.vela-trade { display:flex; flex-direction:column; gap:10px; padding:14px; height:100%; box-sizing:border-box; overflow:auto; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums;
    --vt-warn:#e3a13b; }
/* The header badge sits outside the panel body, so it takes the tones too. */
.vela-trade, .vt-acct {
    /* Gains and losses as text: the candle colors pulled toward the ink, so they read on the panel. */
    --vt-pos:color-mix(in srgb, var(--vela-up) 65%, var(--vela-fg-bright)); --vt-neg:color-mix(in srgb, var(--vela-down) 70%, var(--vela-fg-bright));
    --vt-pos-bg:color-mix(in srgb, var(--vela-up) 14%, var(--vela-surface-elev)); --vt-neg-bg:color-mix(in srgb, var(--vela-down) 14%, var(--vela-surface-elev)); }
:where(.vela-trade) button { font:inherit; color:inherit; cursor:pointer; }
.vela-trade button:focus-visible, .vt-input:focus-within { outline:none; box-shadow:0 0 0 2px var(--vela-focus); }
.vt-acct { display:flex; align-items:center; gap:6px; color:var(--vela-fg-muted); white-space:nowrap; }
.vt-badge { font-size:11px; font-weight:400; padding:2px 8px; border-radius:999px; background:var(--vela-active); color:var(--vela-fg-bright); }
.vt-badge[data-mode=real] { background:var(--vt-neg-bg); color:var(--vt-neg); }
.vela-trade .vt-loss { color:var(--vt-neg); }
.vela-trade .vt-gain { color:var(--vt-pos); }

.vt-card { display:flex; flex-direction:column; padding:12px; border-radius:10px; background:var(--vela-surface-sunken); }
.vt-card-top { display:flex; justify-content:space-between; gap:8px; font-size:12px; color:var(--vela-fg-muted); }
.vt-value { display:flex; align-items:baseline; gap:8px; }
.vt-value b { font-size:24px; font-weight:500; line-height:1.25; color:var(--vela-fg-bright); }
.vt-value em { font-style:normal; font-size:12px; color:var(--vela-fg-muted); }
.vt-card-sub { display:flex; flex-wrap:wrap; gap:0 4px; font-size:12px; color:var(--vela-fg-muted); }
.vt-meter { margin-top:8px; }
.vt-meter > div:first-child { display:flex; justify-content:space-between; gap:8px; font-size:11px; color:var(--vela-fg-muted); }
.vt-meter b { font-weight:400; color:var(--vela-fg-muted); }
.vt-bar { height:4px; margin-top:3px; border-radius:2px; background:var(--vela-border); overflow:hidden; }
.vt-bar > i { display:block; width:0; height:100%; border-radius:inherit; background:var(--vt-pos); transition:width .2s ease-out, background-color .2s; }
.vt-bar[data-level=warn] > i { background:var(--vt-warn); }
.vt-bar[data-level=high] > i { background:var(--vela-danger); }

.vt-sides { position:relative; display:grid; grid-template-columns:1fr 1fr; gap:6px; }
.vt-side { display:flex; flex-direction:column; padding:8px 10px; border:1px solid color-mix(in srgb, currentColor 40%, transparent); border-radius:10px; text-align:left; transition:background-color .12s, border-color .12s, box-shadow .12s; }
.vt-side[data-side=sell] { background:var(--vt-neg-bg); color:var(--vt-neg); }
.vt-side[data-side=buy] { background:var(--vt-pos-bg); color:var(--vt-pos); align-items:flex-end; text-align:right; }
.vt-side[data-side=sell]:hover { background:color-mix(in srgb, var(--vela-down) 22%, var(--vela-surface-elev)); }
.vt-side[data-side=buy]:hover { background:color-mix(in srgb, var(--vela-up) 22%, var(--vela-surface-elev)); }
.vt-side[aria-pressed=true] { border-color:currentColor; box-shadow:inset 0 0 0 1px currentColor; }
.vt-side span { font-size:11px; }
.vt-side b { font-size:13px; font-weight:500; padding:0 3px; margin:0 -3px; border-radius:2px; }
.vt-side b[data-tick=up] { animation:vt-tick-up .7s ease-out; }
.vt-side b[data-tick=down] { animation:vt-tick-down .7s ease-out; }
@keyframes vt-tick-up { from { background:color-mix(in srgb, var(--vela-up) 38%, transparent); } }
@keyframes vt-tick-down { from { background:color-mix(in srgb, var(--vela-down) 38%, transparent); } }
.vt-spread { position:absolute; left:50%; top:50%; translate:-50% -50%; padding:1px 6px; font-size:10px; line-height:14px; border-radius:999px; background:var(--vela-surface-elev); border:1px solid var(--vela-border); color:var(--vela-fg-muted); pointer-events:none; }

.vt-seg { display:flex; gap:4px; padding:3px; border-radius:999px; background:var(--vela-surface-sunken); font-size:12px; }
.vt-seg button { flex:1; padding:3px 0; border:0; border-radius:999px; background:transparent; color:var(--vela-fg-muted); transition:background-color .12s, color .12s; }
.vt-seg button:hover { color:var(--vela-fg); }
.vt-seg button:focus-visible, .vt-chips button:focus-visible { outline:none; box-shadow:0 0 0 2px var(--vela-focus); }
.vt-seg button[aria-selected=true] { background:var(--vela-surface-elev); color:var(--vela-fg-bright); animation:vt-seg-in .32s var(--vd-spring, ease-out); }
@keyframes vt-seg-in { from { scale:.9; opacity:.5; } }

.vt-field { display:flex; flex-direction:column; gap:5px; min-width:0; }
.vt-field:where([hidden]) { display:none; }
.vt-label { display:flex; align-items:center; gap:6px; min-height:16px; color:var(--vela-fg-muted); white-space:nowrap; }
.vt-label > .vt-link { margin-left:auto; }
.vt-link { border:0; padding:0; background:none; color:var(--vela-fg-muted); }
.vt-link:hover { color:var(--vela-fg-bright); }
.vt-input { display:flex; align-items:center; border:1px solid var(--vela-border); border-radius:8px; background:var(--vela-surface-sunken); transition:border-color .12s, opacity .12s; }
.vt-input:hover { border-color:var(--vela-border-strong); }
.vt-input input { flex:1; min-width:0; padding:7px 9px; border:0; outline:0; background:transparent; color:var(--vela-fg-bright); font:inherit; font-size:13px; }
.vt-input input::-webkit-inner-spin-button, .vt-input input::-webkit-outer-spin-button { appearance:none; margin:0; }
.vt-input input::placeholder { color:var(--vela-fg-faint); }
.vt-input em { padding-right:9px; font-style:normal; font-size:11px; color:var(--vela-fg-faint); white-space:nowrap; }
.vt-input.vt-flash { animation:vt-flash .7s ease-out; }
@keyframes vt-flash { from { border-color:var(--vela-accent); box-shadow:0 0 0 3px color-mix(in srgb, var(--vela-accent) 35%, transparent); } }

.vt-size, .vt-exit { display:flex; flex-direction:column; min-width:0; border:1px solid var(--vela-border); border-radius:10px; background:transparent; transition:border-color .12s; }
.vt-size { padding:10px; }
.vt-size:focus-within, .vt-exit:focus-within { border-color:var(--vela-accent); }
.vt-size .vt-input, .vt-exit .vt-input { border:0; border-radius:4px; background:transparent; box-shadow:none; }
.vt-size-top { display:flex; align-items:center; justify-content:space-between; gap:6px; min-width:0; font-size:12px; }
.vt-size-top > span { min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:11.5px; color:var(--vela-fg-muted); }
/* The sizing mode reads as a line of text with a chevron, not a boxed field. */
.vt-size-top .vela-select-trigger { height:auto; min-height:0; padding:0 16px 0 0; gap:4px; border:0; background:none; box-shadow:none; font-size:12px; font-weight:500; color:var(--vela-fg-bright); }
.vt-size-top .vela-select-trigger:hover { background:none; color:var(--vela-accent); }
.vt-size-top .vela-select-chevron { right:0; opacity:1; color:var(--vela-fg-muted); }
.vt-size-top .vela-select { width:auto; min-width:0; }
.vt-size-top .vela-select-sizer { display:none; }
.vt-size .vt-input { justify-content:flex-start; gap:4px; margin-top:2px; }
.vt-size .vt-input input { flex:none; field-sizing:content; min-width:1ch; max-width:100%; padding:0; font-size:22px; font-weight:500; line-height:1.25; }
.vt-size .vt-input em { padding:0; font-size:13px; color:var(--vela-fg-muted); }
.vt-chips { display:flex; flex-wrap:wrap; gap:4px; margin-top:6px; }
.vt-chips button { flex:none; padding:3px 9px; border:1px solid var(--vela-border); border-radius:999px; background:transparent; color:var(--vela-fg); font-size:11px; transition:border-color .12s, color .12s, background-color .12s; }
.vt-chips button:hover { color:var(--vela-fg-bright); border-color:var(--vela-border-strong); }
.vt-chips button[aria-pressed=true] { border-color:transparent; background:var(--vela-fg-bright); color:var(--vela-surface-elev); animation:vt-seg-in .32s var(--vd-spring, ease-out); }

.vt-exits { display:grid; grid-template-columns:1fr 1fr; gap:6px; }
.vt-exit { padding:8px 10px; }
.vt-exit .vt-label { min-height:0; font-size:11px; }
.vt-exit[data-exit=sl] .vt-label { color:var(--vt-neg); }
.vt-exit[data-exit=tp] .vt-label { color:var(--vt-pos); }
.vt-exit .vt-input input { padding:0; font-size:13px; font-weight:500; }
.vt-exit small { min-height:15px; font-size:11px; color:var(--vela-fg-muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }

.vt-rr { display:flex; align-items:center; gap:8px; font-size:12px; }
.vt-rr:where([hidden]) { display:none; }
.vt-rr > span { color:var(--vela-fg-muted); }
.vt-rr > div { flex:1; display:flex; height:6px; overflow:hidden; border-radius:3px; }
.vt-rr > div > i { flex:1 1 0; min-width:4px; transition:flex-grow .2s ease-out; }
.vt-rr > div > i:first-child { background:var(--vt-neg); }
.vt-rr > div > i:last-child { background:var(--vt-pos); }
.vt-rr b { font-weight:500; color:var(--vela-fg-bright); }
.vt-msg:where(:not([hidden])) { display:flex; gap:6px; align-items:baseline; color:var(--vela-danger); font-size:11.5px; }
.vt-msg::before { content:''; flex:none; width:6px; height:6px; border-radius:50%; background:currentColor; translate:0 -1px; }

.vt-submit { position:relative; overflow:hidden; display:flex; flex-direction:column; align-items:center; justify-content:center; padding:10px; border:0; border-radius:10px; color:#fff; transition:filter .12s, background-color .15s, opacity .15s; }
.vt-submit[data-side=buy] { background:var(--vt-pos); }
.vt-submit[data-side=sell] { background:var(--vt-neg); }
.vt-submit b { font-size:13px; font-weight:500; }
.vt-submit small { font-size:11px; opacity:.85; }
.vt-submit:hover:not(:disabled) { filter:brightness(1.08); }
.vt-submit:disabled { opacity:.45; cursor:not-allowed; }
.vt-submit[data-state=armed] { animation:vt-pulse 1s ease-in-out infinite; }
.vt-submit[data-state=done] { animation:vt-pop .35s ease-out; }
.vt-submit[data-state=fail] { animation:vt-shake .4s ease-in-out; }
.vt-drain { position:absolute; left:0; bottom:0; height:3px; width:100%; background:rgb(255 255 255 / .75); transform-origin:left; animation:vt-drain ${CONFIRM_MS}ms linear forwards; }
.vt-spin { width:16px; height:16px; border:2px solid rgb(255 255 255 / .35); border-top-color:#fff; border-radius:50%; animation:vt-spin .7s linear infinite; }
@keyframes vt-item-in { from { opacity:0; translate:0 6px; } }
@keyframes vt-drain { to { transform:scaleX(0); } }
@keyframes vt-pulse { 50% { filter:brightness(1.18); } }
@keyframes vt-pop { 40% { transform:scale(1.03); } }
@keyframes vt-shake { 20%, 60% { transform:translateX(-4px); } 40%, 80% { transform:translateX(4px); } }
@keyframes vt-spin { to { transform:rotate(360deg); } }

.vt-tabbar { display:flex; align-items:flex-end; gap:12px; margin-top:2px; border-bottom:1px solid var(--vela-border); font-size:12px; }
.vt-seg.vt-tabs { gap:12px; padding:0; border-radius:0; background:none; }
.vt-tabs button { flex:none; margin-bottom:-1px; padding:0 0 6px; border-bottom:2px solid transparent; border-radius:0; }
.vt-tabs button[aria-selected=true] { border-bottom-color:var(--vela-fg-bright); background:none; animation:none; }
.vt-tabbar > em { margin-left:auto; padding-bottom:6px; font-style:normal; font-size:11px; color:var(--vela-fg-muted); }
.vt-list { display:flex; flex-direction:column; gap:4px; }
.vt-item { animation:vt-item-in .36s var(--vd-spring, ease-out) backwards; display:grid; grid-template-columns:auto minmax(0, 1fr) auto auto; grid-template-areas:"g t pl x" "g s pl x"; align-items:center; column-gap:8px; padding:6px 4px 6px 8px; border:1px solid var(--vela-border); border-radius:8px; background:transparent; }
.vt-item .vt-tag { grid-area:g; }
.vt-item .vt-t { grid-area:t; min-width:0; color:var(--vela-fg-bright); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.vt-item .vt-s { grid-area:s; min-width:0; color:var(--vela-fg-muted); font-size:11px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.vt-item .vt-pl { grid-area:pl; font-weight:500; }
.vt-tag { padding:1px 6px; border-radius:4px; font-size:11px; text-transform:uppercase; white-space:nowrap; }
.vt-tag[data-side=buy] { background:var(--vt-pos-bg); color:var(--vt-pos); }
.vt-tag[data-side=sell] { background:var(--vt-neg-bg); color:var(--vt-neg); }
.vt-x { grid-area:x; position:relative; overflow:hidden; min-width:24px; height:24px; padding:0 5px; border:1px solid transparent; border-radius:6px; background:transparent; color:var(--vela-fg-muted); font-size:15px; line-height:1; transition:background-color .12s, color .12s, border-color .12s; }
.vt-x:hover { background:var(--vela-hover); color:var(--vela-fg-bright); }
.vt-x[data-armed] { border-color:var(--vela-danger); background:color-mix(in srgb, var(--vela-danger) 18%, transparent); color:var(--vela-danger); font-size:11px; font-weight:600; }
.vt-x[data-armed] .vt-drain { height:2px; background:var(--vela-danger); }
.vt-guards { margin-top:2px; border-top:1px solid var(--vela-border); }
.vt-guards summary { display:flex; align-items:center; gap:6px; padding:10px 0 2px; cursor:pointer; color:var(--vela-fg-muted); font-size:12px; list-style:none; }
.vt-guards summary::-webkit-details-marker { display:none; }
.vt-guards summary::before { content:''; width:5px; height:5px; margin:0 3px 0 1px; border-right:1.5px solid currentColor; border-bottom:1.5px solid currentColor; rotate:-45deg; transition:rotate .15s; }
.vt-guards[open] summary::before { rotate:45deg; }
.vt-guards summary:hover { color:var(--vela-fg-bright); }
.vt-guards summary b { font-weight:400; }
.vt-guards summary .vt-badge { margin-left:auto; }
.vt-guards summary .vt-badge[data-state=clear] { background:var(--vt-pos-bg); color:var(--vt-pos); }
.vt-guards summary .vt-badge[data-state=block] { background:var(--vt-neg-bg); color:var(--vela-danger); }
.vt-guard { padding:3px 0 3px 20px; text-indent:-20px; line-height:22px; font-size:12px; }
.vt-guard label { cursor:pointer; }
.vt-guard input[type=checkbox] { margin:0 6px 0 0; vertical-align:-2px; accent-color:var(--vela-accent); }
.vt-guard input[type=number] { width:46px; margin:0 5px; padding:1px 5px; text-indent:0; border:1px solid var(--vela-border); border-radius:4px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:inherit; -moz-appearance:textfield; appearance:textfield; transition:border-color .12s; }
.vt-guard input[type=number]::-webkit-inner-spin-button, .vt-guard input[type=number]::-webkit-outer-spin-button { -webkit-appearance:none; margin:0; }
.vt-guard input[type=number]:focus { outline:none; border-color:var(--vela-accent); }
.vt-guard input[type=number]:disabled { opacity:.45; }
.vt-guard span { color:var(--vela-fg-muted); }
.vt-guard-status { display:flex; flex-direction:column; gap:2px; margin-top:4px; padding:6px 0 4px; border-top:1px solid var(--vela-border); color:var(--vela-fg-muted); font-size:11px; }
.vt-guard-status:empty { display:none; }
.vt-empty { padding:14px 0; border:1px dashed var(--vela-border); border-radius:8px; color:var(--vela-fg-faint); font-size:12px; text-align:center; }
@media (prefers-reduced-motion: reduce) { .vela-trade *, .vela-trade *::before, .vela-trade *::after { animation:none !important; transition:none !important; } }
`;

/** Errors after which the terminal may or may not have acted on the request. */
const UNSURE = new Set(['timeout', 'bridge-offline', 'terminal-offline']);
/** A finished action: its notice, and for an order the short result the order button shows. */
interface Done {
    notice: ToastNotice;
    text?: string;
}
const num = (input: HTMLInputElement): number => (input.value.trim() === '' ? 0 : Number(input.value));
const signed = (v: number): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${money(Math.abs(v))}`;
const tone = (v: number): string => (v > 0 ? 'vt-gain' : v < 0 ? 'vt-loss' : '');

interface Ticket {
    type: Mt5OrderType;
    entry: number;
    sl: number;
    tp: number;
    sizing: SizingResult | null;
    error: string;
}

/** Works out the order the form describes and why it cannot be sent yet, if it cannot. */
export function readTicket(
    side: 'buy' | 'sell',
    kind: 'market' | 'limit' | 'stop',
    values: { price: number; sl: number; tp: number; mode: SizingMode; size: number },
    snapshot: Mt5Snapshot | null,
    spec: Mt5SymbolSpec | undefined,
): Ticket {
    const type = (kind === 'market' ? side : `${side}_${kind}`) as Mt5OrderType;
    const blank: Ticket = { type, entry: 0, sl: values.sl, tp: values.tp, sizing: null, error: '' };
    if (!snapshot || !spec) return { ...blank, error: 'MetaTrader 5 is not connected.' };
    const entry = kind === 'market' ? (side === 'buy' ? spec.ask : spec.bid) : values.price;
    const ticket = { ...blank, entry };
    const buy = side === 'buy';
    const fmt = (v: number): string => v.toFixed(spec.digits);
    if (!(entry > 0)) return { ...ticket, error: 'Enter the order price.' };
    if (kind !== 'market') {
        const market = buy ? spec.ask : spec.bid;
        const below = entry < market;
        if (kind === 'limit' && below !== buy) return { ...ticket, error: `A ${side} limit must be ${buy ? 'below' : 'above'} the market (${fmt(market)}).` };
        if (kind === 'stop' && below === buy) return { ...ticket, error: `A ${side} stop must be ${buy ? 'above' : 'below'} the market (${fmt(market)}).` };
    }
    if (values.sl > 0 && (values.sl < entry) !== buy) return { ...ticket, error: `The stop loss must be ${buy ? 'below' : 'above'} the entry.` };
    if (values.tp > 0 && (values.tp > entry) !== buy) return { ...ticket, error: `The take profit must be ${buy ? 'above' : 'below'} the entry.` };
    const sizing = positionSize({ mode: values.mode, value: values.size, balance: snapshot.account.balance, entry, stop: values.sl, spec });
    if (sizing.problem === 'no-stop') return { ...ticket, sizing, error: 'Set a stop loss to size by risk.' };
    if (sizing.problem === 'below-min') return { ...ticket, sizing, error: `The size is under the minimum of ${spec.volumeMin} lots.` };
    if (!snapshot.account.tradeAllowed) return { ...ticket, sizing, error: `${snapshot.account.tradeBlocked}.` };
    return { ...ticket, sizing };
}

type Kind = 'market' | 'limit' | 'stop';

/** The guard rows: a switch, its limit (when it has one) and the words around that limit. */
const GUARD_ROWS: Array<{ on: keyof GuardSettings; value?: keyof GuardSettings; before: string; after?: string; title?: string }> = [
    { on: 'news', value: 'newsMinutes', before: 'No orders within', after: 'min of high-impact news' },
    { on: 'dailyLoss', value: 'dailyLossPercent', before: 'Stop at a daily loss of', after: '% of the day\'s start', title: 'Floating losses count. Keep it under your firm\'s daily limit.' },
    { on: 'stopLoss', value: 'maxRiskPercent', before: 'Require a stop loss, risk at most', after: '% a trade' },
    { on: 'noHedge', before: 'No orders against an open trade on the same symbol', title: 'Blocks hedges, and a buy stop and a sell stop waiting together.' },
    { on: 'maxOpen', value: 'maxOpenCount', before: 'At most', after: 'positions and orders open' },
    { on: 'rate', value: 'ratePerMinute', before: 'At most', after: 'new orders a minute' },
];

/**
 * The Trade panel: an order ticket for the active chart's symbol, sized by risk or volume,
 * and the account's open positions and pending orders. Every order, close and cancel takes
 * a second, confirming click within {@link CONFIRM_MS}. `guard`, when given, refuses the orders
 * the user's account guards forbid on the terminal's account.
 */
export function registerTradePanel(router: TradeRouter, guard?: TradeGuard): void {
    registerIcon('desktop-trade', '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13V3M2.5 5.5 5 3l2.5 2.5M11 3v10M8.5 10.5 11 13l2.5-2.5"/></svg>');
    registerSidePanel({
        id: TRADE_PANEL_ID,
        title: 'Trade',
        icon: 'desktop-trade',
        width: 300,
        resizable: true,
        minWidth: 260,
        mount(ctx, body, header) {
            // The tab's account: the terminal's, or the demo account while the tab replays.
            const feed = router.routed(ctx.host);
            injectStyles('vela-trade-style', STYLE);
            let chart: Vela | null = null;
            let symbol = '';
            let side: 'buy' | 'sell' = 'buy';
            // The user picks Market or Pending; `kind` is the pending type the price asks for.
            let pending = false;
            let kind: Kind = 'market';
            const saved = loadSizing();
            let mode: SizingMode = saved.mode;
            let list: 'positions' | 'orders' = 'positions';
            /** The ticket shows on the chart without the panel: a one-click Buy or Sell opened it. */
            let oneClick = false;
            let drawingId: string | null = null;
            let offChart: Array<() => void> = [];
            /** The armed action and when it was armed (its drain bar resumes from there on re-render). */
            let armed: { key: string; at: number; timer: ReturnType<typeof setTimeout>; feed: TradeFeed; login: string } | null = null;
            let busy: string | null = null;
            let result: { state: 'done' | 'fail'; text: string; timer: ReturnType<typeof setTimeout> } | null = null;
            const sizeValues = saved.values;

            // ── header: the account the orders go to ──
            const badge = el('span', { className: 'vt-badge' });
            header.slot.append(el('span', { className: 'vt-acct' }, badge));

            // ── the account at a glance: equity, balance, open result, and the day's loss room ──
            const equity = el('b');
            const currency = el('em');
            const balanceText = el('span');
            const floating = el('span');
            const today = el('span');
            const dayLeft = el('b');
            const dayFill = el('i');
            const dayBar = el('div', { className: 'vt-bar' }, dayFill);
            const dayMeter = el('div', { className: 'vt-meter' }, el('div', {}, el('span', { textContent: 'Daily loss guard' }), dayLeft), dayBar);
            const card = el('div', { className: 'vt-card' },
                el('div', { className: 'vt-card-top' }, el('span', { textContent: 'Equity' }), balanceText),
                el('div', { className: 'vt-value' }, equity, currency),
                el('div', { className: 'vt-card-sub' }, floating, today),
                dayMeter,
            );

            // ── side tiles ──
            const tile = (s: 'buy' | 'sell'): { btn: HTMLButtonElement; price: HTMLElement } => {
                const price = el('b', { textContent: '—' });
                const btn = el('button', { type: 'button', className: 'vt-side' }, el('span', { textContent: s === 'buy' ? 'Buy' : 'Sell' }), price);
                btn.dataset.side = s;
                btn.onclick = () => setSide(s);
                return { btn, price };
            };
            /** Shows a quote; one that moved flashes toward the side it moved to. */
            const quoted = new WeakMap<HTMLElement, number>();
            const tick = (node: HTMLElement, value: number | undefined, digits = 0): void => {
                const last = quoted.get(node);
                node.textContent = value == null ? '—' : formatPrice(value, digits);
                if (value == null) return void quoted.delete(node);
                quoted.set(node, value);
                if (last == null || last === value) return;
                node.removeAttribute('data-tick');
                void node.offsetWidth; // restart the animation
                node.dataset.tick = value > last ? 'up' : 'down';
            };
            const sell = tile('sell');
            const buy = tile('buy');
            const spread = el('span', { className: 'vt-spread' });

            const segmented = <T extends string>(items: Array<[T, string]>, pick: (v: T) => void): { root: HTMLElement; set: (v: T, labels?: Partial<Record<T, string>>) => void } => {
                const buttons = items.map(([value, label]) => {
                    const b = el('button', { type: 'button', textContent: label });
                    b.setAttribute('role', 'tab');
                    b.onclick = () => pick(value);
                    return [value, b] as const;
                });
                const root = el('div', { className: 'vt-seg' }, ...buttons.map(([, b]) => b));
                root.setAttribute('role', 'tablist');
                return {
                    root,
                    set(v, labels) {
                        for (const [value, b] of buttons) {
                            b.setAttribute('aria-selected', String(value === v));
                            if (labels?.[value]) b.textContent = labels[value]!;
                        }
                    },
                };
            };
            const kinds = segmented<'market' | 'pending'>([['market', 'Market'], ['pending', 'Pending']], (k) => setPending(k === 'pending'));

            /** A limit below the market and a stop above it are the same order to the user: a price to wait at. */
            const resolveKind = (): void => {
                const s = spec();
                const p = num(price);
                kind = !pending ? 'market' : s && p > 0 ? kindFor(side, p, s.bid, s.ask) : 'limit';
            };
            /** Change direction: the stop loss and take profit cross the entry with it, each at its distance. */
            function setSide(next: 'buy' | 'sell'): void {
                if (next === side) return;
                const s = spec();
                const from = ticket().entry;
                side = next;
                resolveKind();
                const to = ticket().entry; // a market order enters at the other quote
                if (s && from > 0 && to > 0) {
                    for (const x of [sl, tp]) if (num(x.input) > 0) x.input.value = String(mirrorExit(num(x.input), from, to, s.digits));
                }
                edit();
            }
            /** Switch between a market order and one waiting at a price, seeding that price the first time. */
            function setPending(on: boolean): void {
                pending = on;
                if (!on) price.value = '';
                edit();
            }

            const field = (input: HTMLInputElement, suffix?: HTMLElement): HTMLElement => el('div', { className: 'vt-input' }, input, ...(suffix ? [suffix] : []));
            const numberInput = (label: string): HTMLInputElement => {
                const input = el('input', { type: 'number', step: 'any', min: '0', inputMode: 'decimal' });
                input.setAttribute('aria-label', label);
                input.addEventListener('input', edit);
                return input;
            };

            // ── price (pending only) ──
            const price = numberInput('Order price');
            const priceHint = el('button', { type: 'button', className: 'vt-link' });
            priceHint.onclick = () => {
                const s = spec();
                if (s) price.value = String(side === 'buy' ? s.ask : s.bid);
                edit();
            };
            const priceField = el('div', { className: 'vt-field' }, el('div', { className: 'vt-label' }, el('span', { textContent: 'Price' }), priceHint), field(price));

            // ── size ──
            const modes = createSelect({
                options: (Object.keys(SIZING) as SizingMode[]).map((m) => ({ value: m, label: SIZING[m].label })),
                value: mode,
                size: 'sm',
                list: { host: ctx.host },
                onValueChange: (v) => {
                    sizeValues[mode] = num(size);
                    mode = v as SizingMode;
                    size.value = String(sizeValues[mode]);
                    edit();
                },
            });
            modes.el.setAttribute('aria-label', 'Size by');
            const size = numberInput('Size');
            size.value = String(sizeValues[mode]);
            const sizeUnit = el('em');
            /** What the size comes to: the money at risk and the lots. */
            const sizeEq = el('span');
            const chips = el('div', { className: 'vt-chips' });

            // ── exits: a price sets one, an empty field (or × on its line) leaves it out ──
            const exit = (label: string, which: 'sl' | 'tp'): { root: HTMLElement; input: HTMLInputElement; hint: HTMLElement; box: HTMLElement } => {
                const input = numberInput(label);
                input.placeholder = 'None';
                const hint = el('small');
                const box = field(input);
                const root = el('div', { className: 'vt-exit' }, el('div', { className: 'vt-label' }, el('span', { textContent: label })), box, hint);
                root.dataset.exit = which;
                return { root, input, hint, box };
            };
            const sl = exit('Stop loss', 'sl');
            const tp = exit('Take profit', 'tp');

            // ── reward to risk + submit ──
            const riskPart = el('i');
            const rewardPart = el('i');
            const rrValue = el('b');
            const rr = el('div', { className: 'vt-rr' }, el('span', { textContent: 'R:R' }), el('div', {}, riskPart, rewardPart), rrValue);
            const msg = el('div', { className: 'vt-msg', hidden: true });
            const submit = el('button', { type: 'button', className: 'vt-submit' });

            // ── lists ──
            const lists = segmented<'positions' | 'orders'>([['positions', 'Positions'], ['orders', 'Orders']], (l) => { list = l; renderLists(); });
            lists.root.classList.add('vt-tabs');
            /** The open positions' result together. */
            const listTotal = el('em');
            const items = el('div', { className: 'vt-list' });

            // ── account guards: saved per account, applied to the terminal's account only ──
            const guardCount = el('span', { className: 'vt-badge' });
            const guardStatus = el('div', { className: 'vt-guard-status' });
            const guardInputs = GUARD_ROWS.map((r) => {
                const box = el('input', { type: 'checkbox' });
                const value = r.value ? el('input', { type: 'number', min: '0', step: 'any', inputMode: 'decimal' }) : null;
                value?.setAttribute('aria-label', `${r.before} … ${r.after ?? ''}`);
                const row = el('div', { className: 'vt-guard' }, el('label', {}, box, el('span', { textContent: r.before })), ...(value ? [value, el('span', { textContent: r.after ?? '' })] : []));
                if (r.title) row.title = r.title;
                return { r, box, value, row };
            });
            const guards = el('details', { className: 'vt-guards' },
                el('summary', {}, el('b', { textContent: 'Account guards' }), guardCount),
                ...guardInputs.map(({ row }) => row),
                guardStatus,
            );
            /** The account whose guards the inputs show; inputs are only rewritten when it changes. */
            let guardAccount: string | null = null;
            /** How many guards are on for that account. */
            let guardsOn = 0;
            const saveGuards = (): void => {
                if (!guard || !guardAccount) return;
                const next: GuardSettings = { ...guard.settings(guardAccount) };
                for (const { r, box, value } of guardInputs) {
                    (next as unknown as Record<string, unknown>)[r.on] = box.checked;
                    const v = value ? Number(value.value) : NaN;
                    if (r.value && v > 0 && Number.isFinite(v)) (next as unknown as Record<string, unknown>)[r.value] = v;
                }
                guard.save(guardAccount, next);
                renderTicket();
            };
            for (const { box, value } of guardInputs) {
                box.addEventListener('change', saveGuards);
                value?.addEventListener('change', saveGuards);
            }

            body.append(el('div', { className: 'vela-trade' },
                card,
                el('div', { className: 'vt-sides' }, sell.btn, buy.btn, spread),
                kinds.root,
                priceField,
                el('div', { className: 'vt-size' }, el('div', { className: 'vt-size-top' }, modes.el, sizeEq), field(size, sizeUnit), chips),
                el('div', { className: 'vt-exits' }, sl.root, tp.root),
                rr,
                msg,
                submit,
                el('div', { className: 'vt-tabbar' }, lists.root, listTotal),
                items,
                ...(guard ? [guards] : []),
            ));

            const spec = (): Mt5SymbolSpec | undefined => (symbol ? feed.specOf(symbol) : undefined);
            const ticket = (): Ticket => readTicket(side, kind, { price: num(price), sl: num(sl.input), tp: num(tp.input), mode, size: num(size) }, feed.snapshot, spec());
            const live = (): boolean => router.feedFor(ctx.host) === router.live;
            /** Why the account guards refuse the ticket's order, or ''. */
            const guardError = (t: Ticket): string => (guard && live() && !t.error && symbol ? guard.check({ symbol, type: t.type, risk: t.sizing?.risk ?? null, currencyProfit: spec()?.currencyProfit }) : '');

            const renderGuards = (): void => {
                if (!guard) return;
                const a = router.live.snapshot?.account;
                const key = a ? `${a.login}@${a.server}` : '';
                const g = key ? guard.settings(key) : DEFAULT_GUARDS;
                if (key !== guardAccount) {
                    guardAccount = key;
                    for (const { r, box, value } of guardInputs) {
                        box.checked = g[r.on] as boolean;
                        if (value && r.value) value.value = String(g[r.value]);
                    }
                }
                guardsOn = GUARD_ROWS.filter((r) => g[r.on]).length;
                for (const { box, value } of guardInputs) {
                    box.disabled = !key;
                    if (value) value.disabled = !key || !box.checked;
                }
                const lines: string[] = [];
                if (!a) lines.push('Connect MetaTrader 5 to set the guards.');
                else {
                    if (!live()) lines.push('This tab replays: the guards hold on the MetaTrader 5 account only.');
                    if (g.dailyLoss) {
                        const d = guard.day();
                        const budget = d.ref == null ? 0 : (d.ref * g.dailyLossPercent) / 100;
                        lines.push(d.ref == null ? 'Reading the day\'s starting balance…' : `Today −${money(Math.max(0, d.ref - a.equity))} of ${money(budget)} · day start ${d.estimate ? '≈ ' : ''}${money(d.ref)}`);
                    }
                    if (g.news) {
                        const cal = guard.calendar;
                        const now = Date.now();
                        const currencies = symbolCurrencies(symbol, spec()?.currencyProfit);
                        const next = cal.events().find((e) => e.time >= now - g.newsMinutes * 60_000 && (e.currency === 'ALL' || currencies.includes(e.currency)));
                        if (cal.error && !cal.events().length) lines.push(`News calendar unavailable (${cal.error}): the news guard cannot hold.`);
                        else if (!cal.events().length) lines.push('Loading the news calendar…');
                        else lines.push(next ? `Next news: ${next.currency} ${next.title}, ${new Date(next.time).toLocaleString([], { weekday: 'short', hour: '2-digit', minute: '2-digit' })}` : `No more high-impact ${currencies.join('/')} news this week.`);
                    }
                }
                const text = lines.join('\n');
                if (guardStatus.dataset.text !== text) {
                    guardStatus.dataset.text = text;
                    guardStatus.replaceChildren(...lines.map((line) => el('div', { textContent: line })));
                }
            };

            const disarm = (): void => {
                if (armed) clearTimeout(armed.timer);
                armed = null;
            };
            const loginNow = (): string => {
                const a = feed.snapshot?.account;
                return a ? `${a.login}@${a.server}` : '';
            };
            // A confirming click must reach the account the first click armed: a replay that ends, or a
            // terminal that logs in elsewhere, in between would otherwise send it to another account.
            const armedElsewhere = (): boolean => armed !== null && (armed.feed !== router.feedFor(ctx.host) || armed.login !== loginNow());
            const drain = (): HTMLElement => {
                const bar = el('i', { className: 'vt-drain' });
                if (armed) bar.style.animationDelay = `${-(Date.now() - armed.at)}ms`;
                return bar;
            };
            /** First click arms `key`; a second click within the window runs `action`. */
            const confirmThen = (key: string, action: () => Promise<Done>): void => {
                if (busy) return;
                if (armed?.key !== key || armedElsewhere()) {
                    disarm();
                    armed = { key, at: Date.now(), timer: setTimeout(() => { armed = null; render(); }, CONFIRM_MS), feed: router.feedFor(ctx.host), login: loginNow() };
                    render();
                    return;
                }
                disarm();
                busy = key;
                render();
                const finish = (state: 'done' | 'fail', text: string): void => {
                    busy = null;
                    if (key === 'place') {
                        if (state === 'done') fresh(); // its order is out: the next ticket starts clean
                        if (result) clearTimeout(result.timer);
                        result = { state, text, timer: setTimeout(() => { result = null; render(); }, RESULT_MS) };
                    }
                    feed.refresh();
                    render();
                };
                action().then(
                    (done) => { ctx.toast(done.notice, 'success'); finish('done', done.text ?? ''); },
                    (err: Error & { code?: string }) => {
                        // A request lost on the way back may still have reached the terminal: a retry could double it.
                        if (err.code && UNSURE.has(err.code)) {
                            ctx.toast(`${err.message}. It may still have gone through: check Positions and Orders before you retry.`, 'error');
                            finish('fail', 'Status unknown');
                        } else {
                            ctx.toast(err.message, 'error');
                            finish('fail', 'Rejected');
                        }
                    },
                );
            };

            const renderTicket = (): void => {
                const s = spec();
                // A pending order always has a price to drag, even before the user types one (a new
                // symbol clears it), so its lines are on the chart the moment Pending is picked.
                if (pending && s && !(num(price) > 0)) price.value = String(pendingSeed(side, s.bid, s.ask, s.digits, s.tickSize));
                const t = ticket();
                const a = feed.snapshot?.account;
                badge.textContent = a ? `${a.mode.charAt(0).toUpperCase()}${a.mode.slice(1)} · ${a.server.split(/[-\s]/)[0]}` : 'Offline';
                badge.dataset.mode = a?.mode ?? '';
                renderCard();
                header.slot.title = a ? `${a.server} · #${a.login} · Balance ${money(a.balance)} ${a.currency}` : 'MetaTrader 5 is not connected';

                sell.btn.setAttribute('aria-pressed', String(side === 'sell'));
                buy.btn.setAttribute('aria-pressed', String(side === 'buy'));
                tick(sell.price, s?.bid, s?.digits);
                tick(buy.price, s?.ask, s?.digits);
                spread.textContent = s ? String(Number((s.ask - s.bid).toFixed(s.digits))) : '';
                spread.hidden = !s;

                resolveKind();
                kinds.set(pending ? 'pending' : 'market');
                priceField.hidden = !pending;
                priceHint.textContent = s ? `${side === 'buy' ? 'Ask' : 'Bid'} ${formatPrice(side === 'buy' ? s.ask : s.bid, s.digits)}` : '';
                price.placeholder = s ? formatPrice(side === 'buy' ? s.ask : s.bid, s.digits) : '';

                if (modes.value !== mode) modes.setValue(mode);
                sizeUnit.textContent = mode === 'risk-percent' ? '%' : mode === 'risk-money' ? (a?.currency ?? '') : 'lots';
                if (chips.dataset.mode !== mode) {
                    chips.dataset.mode = mode;
                    chips.replaceChildren(...SIZING[mode].presets.map((v) => {
                        const b = el('button', { type: 'button', textContent: mode === 'risk-percent' ? `${v}%` : String(v) });
                        b.dataset.value = String(v);
                        b.onclick = () => { size.value = String(v); edit(); };
                        return b;
                    }));
                }
                for (const b of chips.children) b.setAttribute('aria-pressed', String(num(size) === Number((b as HTMLElement).dataset.value)));

                const lots = t.sizing?.lots ?? 0;
                const risk = t.sizing?.risk ?? null;
                const reward = s && lots > 0 && t.tp > 0 ? (Math.abs(t.tp - t.entry) / s.tickSize) * s.tickValueProfit * lots : null;
                // Each exit's distance from the entry, and what it books at the ticket's size.
                for (const [x, booked, sign] of [[sl, lots > 0 ? risk : null, '−'], [tp, reward, '+']] as const) {
                    const v = num(x.input);
                    const dist = v > 0 && t.entry > 0 && s ? `${v > t.entry ? '+' : '−'}${formatPrice(Math.abs(v - t.entry), s.digits)}` : '';
                    setText(x.hint, dist && booked != null ? `${dist} · ${sign}${money(booked)}` : dist);
                }
                const comes = [mode !== 'risk-money' && risk != null && lots > 0 ? `${money(risk)} ${a?.currency ?? ''}`.trim() : '', mode !== 'lots' && lots > 0 ? `${lots} lots` : ''].filter(Boolean);
                setText(sizeEq, comes.length ? `= ${comes.join(' · ')}` : '');
                sizeEq.title = sizeEq.textContent ?? '';
                const ratio = t.sl > 0 && t.tp > 0 && t.entry > 0 ? Math.abs(t.tp - t.entry) / Math.abs(t.entry - t.sl) : null;
                rr.hidden = ratio == null;
                if (ratio != null) {
                    rewardPart.style.flexGrow = String(ratio);
                    setText(rrValue, `1 : ${ratio.toFixed(1)}`);
                }

                renderGuards();
                const blocked = guardError(t);
                // The guards hold on the terminal's account only: a replaying tab shows just how many are on.
                setText(guardCount, guardsOn ? `${guardsOn} on${live() && a ? (blocked ? ' · blocking' : ' · all clear') : ''}` : '');
                guardCount.hidden = !guardsOn;
                guardCount.dataset.state = live() && a ? (blocked ? 'block' : 'clear') : '';
                // Without a calendar the news guard lets orders through: say so where the order is sent.
                const newsDown = guard && live() && a && guard.settings(`${a.login}@${a.server}`).news && guard.calendar.error && !guard.calendar.events().length ? 'The news guard is not holding: the news calendar could not load.' : '';
                const warn = t.error || blocked || newsDown || (t.sizing?.problem === 'above-max' ? `Cut to the ${s?.volumeMax} lot maximum.` : '');
                msg.textContent = warn;
                msg.hidden = !warn;

                const verb = `${side === 'buy' ? 'Buy' : 'Sell'}${kind === 'market' ? '' : kind === 'limit' ? ' Limit' : ' Stop'}`;
                const at = kind === 'market' ? 'at market' : s && t.entry > 0 ? `@ ${formatPrice(t.entry, s.digits)}` : '';
                submit.dataset.side = side;
                submit.disabled = busy !== null || Boolean(t.error) || Boolean(blocked);
                submit.dataset.state = busy === 'place' ? 'busy' : result ? result.state : armed?.key === 'place' ? 'armed' : '';
                const face: [string, string] = busy === 'place' ? ['', '']
                    : result ? [result.state === 'done' ? '✓ Sent' : '✕ Rejected', result.text]
                        : armed?.key === 'place' ? [`Confirm ${verb.toLowerCase()} ${lots}`, `${symbol} ${at} · click again`]
                            : [`${verb} ${lots > 0 ? `${lots} lots` : ''}`.trim(), `${symbol} ${at}`.trim()];
                const key = `${submit.dataset.state}|${face.join('|')}`;
                if (submit.dataset.key !== key) {
                    submit.dataset.key = key;
                    if (busy === 'place') submit.replaceChildren(el('span', { className: 'vt-spin' }));
                    else submit.replaceChildren(el('b', { textContent: face[0] }), el('small', { textContent: face[1] }), ...(armed?.key === 'place' ? [drain()] : []));
                }
            };

            /** List rows by action key, updated in place: a row rebuilt under the pointer would eat the click. */
            const rows = new Map<string, { root: HTMLElement; tag: HTMLElement; title: HTMLElement; pl: HTMLElement; sub: HTMLElement; btn: HTMLButtonElement; run: () => Promise<Done>; state: string }>();
            const row = (key: string, label: string, run: () => Promise<Done>): { tag: HTMLElement; title: HTMLElement; pl: HTMLElement; sub: HTMLElement; root: HTMLElement } => {
                let r = rows.get(key);
                if (!r) {
                    const btn = el('button', { type: 'button', className: 'vt-x' });
                    btn.setAttribute('aria-label', label);
                    btn.onclick = () => confirmThen(key, () => rows.get(key)!.run());
                    const parts = { tag: el('span', { className: 'vt-tag' }), title: el('div', { className: 'vt-t' }), pl: el('div', { className: 'vt-pl' }), sub: el('div', { className: 'vt-s' }) };
                    r = { ...parts, btn, run, state: '', root: el('div', { className: 'vt-item' }, parts.tag, parts.title, parts.pl, parts.sub, btn) };
                    rows.set(key, r);
                }
                r.run = run;
                const on = armed?.key === key;
                const state = `${on}|${busy === key}`;
                if (state !== r.state) {
                    r.state = state;
                    r.btn.replaceChildren(busy === key ? '…' : on ? label : '×', ...(on ? [drain()] : []));
                    r.btn.toggleAttribute('data-armed', on);
                }
                r.btn.disabled = busy !== null;
                return r;
            };
            const setText = (node: HTMLElement, text: string, className?: string): void => {
                if (node.textContent !== text) node.textContent = text;
                if (className !== undefined && node.className !== className) node.className = className;
            };
            const setTag = (node: HTMLElement, side: string, text: string): void => {
                if (node.dataset.side !== side) node.dataset.side = side;
                setText(node, text);
            };

            /** The account card: equity, balance, the open trades' result and, with its guard on, the day's loss room. */
            const renderCard = (): void => {
                const a = feed.snapshot?.account;
                setText(equity, a ? money(a.equity) : '—');
                setText(currency, a?.currency ?? '');
                setText(balanceText, a ? `Balance ${money(a.balance)}` : '');
                const open = a ? a.equity - a.balance : 0;
                setText(floating, a ? `Floating ${signed(open)}` : 'MetaTrader 5 is not connected', tone(open));
                const g = guard && live() && a ? guard.settings(`${a.login}@${a.server}`) : null;
                const ref = guard && g ? guard.day().ref : null;
                const day = a && ref != null ? a.equity - ref : null;
                setText(today, day != null ? `· Today ${signed(day)}` : '', tone(day ?? 0));
                const budget = g?.dailyLoss && ref != null ? (ref * g.dailyLossPercent) / 100 : 0;
                dayMeter.hidden = !(a && budget > 0);
                if (a && ref != null && budget > 0) {
                    const lost = Math.max(0, ref - a.equity);
                    const used = Math.min(1, lost / budget);
                    setText(dayLeft, `${money(Math.max(0, budget - lost))} left`);
                    dayFill.style.width = `${used * 100}%`;
                    dayBar.dataset.level = used >= 0.8 ? 'high' : used >= 0.5 ? 'warn' : '';
                }
            };
            const empty = el('div', { className: 'vt-empty' });

            const renderLists = (): void => {
                const snap = feed.snapshot;
                const positions = snap?.positions ?? [];
                const orders = snap?.orders ?? [];
                lists.set(list, { positions: `Positions${positions.length ? ` ${positions.length}` : ''}`, orders: `Orders${orders.length ? ` ${orders.length}` : ''}` });
                const total = positions.reduce((sum, p) => sum + p.profit + p.swap, 0);
                setText(listTotal, positions.length ? signed(total) : '', tone(total));
                const stopsOf = (sl: number, tp: number, digits: number): string => [sl > 0 ? `SL ${formatPrice(sl, digits)}` : '', tp > 0 ? `TP ${formatPrice(tp, digits)}` : ''].filter(Boolean).join(' · ');
                const shown = list === 'positions'
                    ? positions.map((p) => {
                        const r = row(`close:${p.ticket}`, 'Close', () => feed.trading.closePosition(p.ticket).then(() => ({ notice: tradeNotice('Position closed on', p.symbol, p.side, p.volume) })));
                        const pl = p.profit + p.swap;
                        setTag(r.tag, p.side, p.side);
                        setText(r.title, `${p.symbol} ${p.volume}`);
                        setText(r.pl, `${pl >= 0 ? '+' : ''}${money(pl)}`, `vt-pl ${pl >= 0 ? 'vt-gain' : 'vt-loss'}`);
                        setText(r.sub, [formatPrice(p.price, p.digits), stopsOf(p.sl, p.tp, p.digits)].filter(Boolean).join(' · '));
                        return r.root;
                    })
                    : orders.map((o) => {
                        const r = row(`cancel:${o.ticket}`, 'Cancel', () => feed.trading.cancelOrder(o.ticket).then(() => ({ notice: tradeNotice(`${o.type.endsWith('limit') ? 'Limit' : 'Stop'} order cancelled on`, o.symbol, o.type.startsWith('sell') ? 'sell' : 'buy', o.volume, formatPrice(o.price, o.digits)) })));
                        setTag(r.tag, o.type.split('_')[0] ?? '', o.type.replace('_', ' '));
                        setText(r.title, `${o.symbol} ${o.volume}`);
                        setText(r.pl, formatPrice(o.price, o.digits));
                        setText(r.sub, stopsOf(o.sl, o.tp, o.digits) || 'No stop loss or take profit');
                        return r.root;
                    });
                const live = new Set(shown);
                for (const [key, r] of rows) if (!live.has(r.root)) rows.delete(key);
                setText(empty, list === 'positions' ? 'No open positions' : 'No pending orders');
                const next = shown.length ? shown : [empty];
                if (next.length !== items.children.length || next.some((node, i) => items.children[i] !== node)) items.replaceChildren(...next);
            };

            const render = (): void => {
                renderTicket();
                renderLists();
                ticketLines.changed();
            };

            function edit(): void {
                disarm();
                sizeValues[mode] = num(size);
                saveSizing(mode, sizeValues);
                resolveKind();
                renderTicket();
                ticketLines.changed();
            }

            const flash = (...boxes: HTMLElement[]): void => {
                for (const box of boxes) {
                    box.classList.remove('vt-flash');
                    void box.offsetWidth; // restart the animation
                    box.classList.add('vt-flash');
                }
            };

            /** Copies a Long or Short Position drawing's entry, stop and target into the ticket. */
            const fillFromDrawing = (): void => {
                const s = spec();
                const d = drawingId ? chart?.drawings.all().find((x) => x.id === drawingId) : undefined;
                if (!d || (d.type !== 'position' && d.type !== 'shortposition') || !s) return;
                const [entry, stop, target] = d.anchors;
                if (!entry || !stop || !target) return;
                side = d.type === 'position' ? 'buy' : 'sell';
                pending = orderTypeFor(side, entry.price, s) !== side;
                price.value = entry.price.toFixed(s.digits);
                sl.input.value = stop.price.toFixed(s.digits);
                tp.input.value = target.price.toFixed(s.digits);
                edit();
                flash(price.parentElement!, sl.box, tp.box);
            };

            /** Stops keeping the panel's symbol fresh in the trade feed. */
            let unwatch: (() => void) | null = null;
            /** The ticket has been set up (a price, a stop, a target, or opened from a chart): it is kept. */
            const setUp = (): boolean => oneClick || pending || num(sl.input) > 0 || num(tp.input) > 0;
            const follow = (next: string): void => {
                symbol = next;
                unwatch?.();
                unwatch = feed.watch(symbol);
            };
            /** Clear the ticket and take the active chart's symbol. */
            const fresh = (): void => {
                disarm();
                pending = false;
                oneClick = false;
                price.value = sl.input.value = tp.input.value = '';
                onSymbol();
            };
            const onSymbol = (): void => {
                if (!chart) return;
                const next = chartSymbol(chart);
                if (next === symbol) return;
                // A ticket set up on another chart stays on its symbol until it is cancelled or sent.
                if (symbol && setUp()) return;
                follow(next);
                price.value = sl.input.value = tp.input.value = '';
                oneClick = false;
                disarm();
                render();
            };

            submit.onclick = () => {
                const t = ticket();
                const lots = t.sizing?.lots ?? 0;
                if (t.error || guardError(t) || !(lots > 0)) return;
                const waits = kind !== 'market';
                confirmThen('place', () => {
                    // The guards ask again as the order goes out: news or a loss may have come since the first click.
                    const why = guardError(ticket());
                    if (why) return Promise.reject(new Error(why));
                    if (guard && live()) guard.sent();
                    return feed.trading
                        .placeOrder({ symbol, type: t.type, volume: lots, price: waits ? t.entry : undefined, sl: t.sl || undefined, tp: t.tp || undefined, comment: 'Zentra' })
                        .then((r) => {
                            const digits = spec()?.digits ?? 5;
                            return waits
                                ? { text: `Order #${r.order} placed`, notice: tradeNotice(`${t.type.endsWith('limit') ? 'Limit' : 'Stop'} order placed on`, symbol, side, lots, formatPrice(t.entry, digits)) }
                                : { text: `Filled ${r.volume} @ ${r.price}`, notice: tradeNotice('Market order executed on', symbol, side, r.volume, formatPrice(r.price, digits)) };
                        });
                });
            };

            const shown = (): boolean => body.getClientRects().length > 0 && body.offsetWidth > 0;
            // The account reports on every quote and every replayed bar: draw once a frame at most,
            // and not at all while the panel is closed (opening it draws).
            let frame = 0;
            const offFeed = feed.on(() => {
                if (armedElsewhere()) disarm();
                if (frame || !(shown() || oneClick)) return;
                frame = requestAnimationFrame(() => {
                    frame = 0;
                    render();
                });
            });

            // The ticket as the chart's lines see it and edit it (see ticket.ts).
            const offBridge = ticketLines.attach({
                view(): TicketView | null {
                    const s = spec();
                    if (!s) return null;
                    const t = ticket();
                    return {
                        open: shown() || oneClick, symbol, side, kind,
                        entry: t.entry, sl: t.sl, tp: t.tp, lots: t.sizing?.lots ?? 0,
                        digits: s.digits, tickSize: s.tickSize, tickValueProfit: s.tickValueProfit, tickValueLoss: s.tickValueLoss, bid: s.bid, ask: s.ask,
                        armed: armed?.key === 'place', busy: busy === 'place',
                    };
                },
                edit(change: TicketEdit): void {
                    const digits = spec()?.digits ?? 5;
                    if (change.side) setSide(change.side);
                    if (change.kind) pending = change.kind !== 'market';
                    if (change.price != null) price.value = change.price.toFixed(digits);
                    for (const [key, exit] of [['sl', sl], ['tp', tp]] as const) {
                        if (!(key in change)) continue;
                        const v = change[key];
                        exit.input.value = v != null ? v.toFixed(digits) : '';
                    }
                    edit();
                },
                place: () => {
                    // The chart's ticket has no message line: say why a guard holds the order back.
                    const why = guardError(ticket());
                    if (why) ctx.toast(why, 'error');
                    else submit.click();
                },
                close: () => {
                    header.close();
                    fresh();
                    ticketLines.changed();
                },
                start(next) {
                    // A fresh market ticket on the chart, sized by the panel's last settings.
                    if (chart && chartSymbol(chart) !== symbol) follow(chartSymbol(chart));
                    disarm();
                    pending = false;
                    side = next;
                    price.value = sl.input.value = tp.input.value = '';
                    oneClick = true;
                    feed.refresh();
                    edit();
                },
                sizing: () => ({ mode, value: num(size), unit: mode === 'risk-percent' ? '%' : mode === 'risk-money' ? (feed.snapshot?.account.currency ?? '') : 'lots' }),
                setSize(value) {
                    if (!(value > 0)) return;
                    size.value = String(value);
                    edit();
                },
            }, body);
            // The lines show only while the panel does: follow its width as it opens and closes.
            const watch = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => ticketLines.changed());
            watch?.observe(body);
            return {
                onChart(next) {
                    for (const off of offChart) off();
                    chart = next;
                    drawingId = null;
                    offChart = [
                        next.on('market:changed', onSymbol),
                        next.on('drawing:selected', ({ id }) => { drawingId = id; fillFromDrawing(); }),
                        next.on('drawing:edited', ({ id }) => { if (id === drawingId) fillFromDrawing(); }),
                        // "Create limit order" on a position's toolbar: open the ticket on its levels. Nothing is
                        // sent until the ticket's own Buy / Sell is pressed twice.
                        next.on('drawing:position-order', ({ id }) => {
                            drawingId = id;
                            ctx.togglePanel(TRADE_PANEL_ID, true);
                            feed.refresh();
                            fillFromDrawing();
                        }),
                    ];
                    onSymbol();
                },
                onOpen() {
                    // An opening starts a fresh market ticket at the current price, unless one is set up
                    // already. "Create limit order" opens the panel first and fills the ticket from the
                    // position after.
                    if (!setUp()) fresh();
                    feed.refresh();
                    render();
                },
                destroy() {
                    disarm();
                    if (result) clearTimeout(result.timer);
                    cancelAnimationFrame(frame);
                    offFeed();
                    unwatch?.();
                    offBridge();
                    watch?.disconnect();
                    for (const off of offChart) off();
                },
            };
        },
    });
}
