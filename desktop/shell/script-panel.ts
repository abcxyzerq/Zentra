import { registerDefaultEngine, registerIcon, registerSidePanel, registerStatePersistence, type ExternalIndicatorEntry } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { injectStyles } from '../../src/ui';
import { createButton } from '@luxalgo/vela-ui/button';
import { DropdownMenu, type MenuItemDescriptor } from '@luxalgo/vela-ui/dropdown-menu';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { createInput } from '@luxalgo/vela-ui/input';
import { el } from '../lib/dom';
import { modal } from '../lib/modal';
import { SCRIPT_LANGUAGE, ScriptEngine, type SpecLookup } from '../indicators/script/engine';
import type { AlgoRunner } from '../algo/runner';
import { chartSymbol } from '../trading/trade-feed';
import { createCodeEditor } from './code-editor';
import { confirmDelete, runOnChart, scriptOnChart, SCRIPT_PANEL_ID } from './script-library';
import { isStrategy, scriptStore, type SavedScript } from './script-store';

export const BACKTEST_PANEL_ID = 'desktop.backtest';

const TEMPLATES = {
    indicator: `// Indicator scripts are JavaScript. See the "Indicator scripts" guide.
indicator('My EMA', { overlay: true });

const length = input('length', 20, { title: 'Length', min: 1 });

plot(ta.ema(close, length), 'EMA', { color: '#f0b90b', width: 2 });
`,
    strategy: `// Strategies end with target(). See the "Algo trading" guide.
strategy('MA cross', { overlay: true, volume: 0.1 });

const fast = ta.ema(close, input('fast', 9, { min: 1 }));
const slow = ta.ema(close, input('slow', 21, { min: 1 }));
const up = ta.crossover(fast, slow);
const down = ta.crossunder(fast, slow);

// 1 = long, -1 = short, null = keep what you have.
target(close.map((_, i) => (up[i] ? 1 : down[i] ? -1 : null)));

plot(fast, 'Fast', { color: '#f0b90b' });
plot(slow, 'Slow', { color: '#2962ff' });
`,
};

const STYLE = `
.vela-script { display:flex; flex-direction:column; height:100%; box-sizing:border-box; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg);
  --vs-kw:#c792ea; --vs-str:#9ccc65; --vs-num:#f78c6c; --vs-com:var(--vela-fg-muted); --vs-fn:#82aaff; --vs-prop:#80cbc4; --vs-type:#ffcb6b; --vs-punct:var(--vela-fg); }
:root:is([data-vd-shade='light'], [data-vd-shade='tint']) .vela-script { --vs-kw:#1f5fe0; --vs-str:#2e7d32; --vs-num:#c2410c; --vs-fn:#7b3fbf; --vs-prop:#0f766e; --vs-type:#b45309; }
.vs-head { display:flex; align-items:center; gap:8px; padding:8px 10px; border-bottom:1px solid var(--vela-border); }
.vs-title { all:unset; box-sizing:border-box; display:flex; align-items:center; gap:6px; min-width:0; flex:0 1 auto; padding:4px 8px; border-radius:6px; cursor:pointer; font-size:15px; font-weight:600; color:var(--vela-fg-bright); }
.vs-title:hover, .vs-title[aria-expanded='true'] { background:var(--vela-hover); }
.vs-title:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.vs-title-text { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.vs-title .vela-icon { flex:none; }
.vs-dirty:where(:not([hidden])) { display:inline-block; }
.vs-dirty { flex:none; width:7px; height:7px; border-radius:50%; background:var(--vela-accent, #2962ff); }
.vs-spacer { flex:1; }
.vs-editor { flex:1; min-height:0; overflow:hidden; }
.vs-editor .cm-editor { height:100%; }
.vs-foot { display:flex; align-items:center; gap:8px; padding:6px 10px; border-top:1px solid var(--vela-border); min-height:30px; }
.vs-status { flex:1; min-width:0; font-size:12px; color:var(--vela-fg-muted); overflow-wrap:anywhere; }
.vs-status[data-kind=error] { color:var(--vela-danger); }
.vs-keys { flex:none; font-size:11px; color:var(--vela-fg-faint, var(--vela-fg-muted)); }
.vs-stats { padding:6px 10px; border-top:1px solid var(--vela-border); font-size:12px; color:var(--vela-fg-muted); font-variant-numeric:tabular-nums; }
.vs-stats b { font-weight:500; color:var(--vela-fg-bright); }
.vs-live:where(:not([hidden])) { display:flex; }
.vs-live { align-items:center; gap:8px; padding:6px 10px 8px; border-top:1px solid var(--vela-border); }
.vs-live-text { flex:1; min-width:0; font-size:12px; color:var(--vela-fg-muted); font-variant-numeric:tabular-nums; }
.vs-live-text[data-kind=error] { color:var(--vela-danger); }
.vs-live-btn[data-armed] { background:var(--vela-danger); border-color:var(--vela-danger); color:#fff; }
`;

/** Restores one saved indicator from a layout, or null for an entry that is not one. */
function savedIndicator(value: unknown): ExternalIndicatorEntry | null {
    if (!value || typeof value !== 'object') return null;
    const v = value as Record<string, unknown>;
    if (typeof v.id !== 'string' || typeof v.script !== 'string') return null;
    return {
        id: v.id,
        name: typeof v.name === 'string' ? v.name : 'Script',
        script: v.script,
        language: SCRIPT_LANGUAGE,
        ...(v.inputs && typeof v.inputs === 'object' ? { inputs: v.inputs as ExternalIndicatorEntry['inputs'] } : {}),
        ...(v.hidden === true ? { hidden: true } : {}),
    };
}

/**
 * The Script tab in the right rail: write indicators in JavaScript and add them to the chart in
 * front. Registers the `js` engine for every chart too, so saved layouts reload their scripts;
 * `specOf` gives strategies the symbol details their backtest values trades with, and `algo`,
 * given in the main window only, runs strategies live through the ZentraAlgo Expert Advisor.
 */
export function registerScriptPanel(specOf?: SpecLookup, algo?: AlgoRunner): void {
    registerDefaultEngine(SCRIPT_LANGUAGE, () => new ScriptEngine(specOf));
    // The layout keeps each chart's script indicators, with the code they ran.
    registerStatePersistence({
        key: 'zentra.scripts',
        scope: 'cell',
        serialize: (ctx) => {
            const list = ctx.chart
                .indicators()
                .filter((h) => h.language === SCRIPT_LANGUAGE && h.source !== undefined)
                .map((h) => ({ id: h.id, name: h.title, script: h.source, inputs: h.inputValues(), ...(h.visible ? {} : { hidden: true }) }));
            return list.length ? list : undefined;
        },
        restore: (payload, ctx) => {
            if (!Array.isArray(payload)) return;
            for (const entry of payload.map(savedIndicator)) if (entry) ctx.addIndicator(entry);
        },
    });
    registerIcon(
        'desktop-script',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 4.5 2 8l3.5 3.5M10.5 4.5 14 8l-3.5 3.5M9 3 7 13"/></svg>',
    );
    registerIcon('desktop-play', '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><path d="M4.5 3v10l8.5-5z"/></svg>');
    registerSidePanel({
        id: SCRIPT_PANEL_ID,
        title: 'Script',
        icon: 'desktop-script',
        width: 520,
        resizable: true,
        minWidth: 340,
        maximizable: true,
        mount(ctx, body) {
            injectStyles('vela-script-style', STYLE);
            let chart: Vela | undefined;
            let current: SavedScript;
            let busy = false;
            /** The Start press waiting for its confirming second press. */
            let armed: ReturnType<typeof setTimeout> | null = null;

            const titleText = el('span', { className: 'vs-title-text' });
            const title = el('button', { type: 'button', className: 'vs-title', ariaLabel: 'Scripts' });
            title.append(iconEl('desktop-script'), titleText, iconEl('chevron-down'));
            const dirty = el('span', { className: 'vs-dirty', title: 'Unsaved changes', hidden: true });
            const run = createButton({ text: 'Add to chart', icon: 'desktop-play', variant: 'outline', size: 'sm', onClick: () => void runCurrent() });
            const save = createButton({ text: 'Save', variant: 'ghost', size: 'sm', onClick: () => saveCurrent() });
            const editorHost = el('div', { className: 'vs-editor' });
            const status = el('div', { className: 'vs-status' });
            const backtest = createButton({ text: 'Backtest →', variant: 'ghost', size: 'xs', onClick: () => openBacktest() });
            const keys = el('div', { className: 'vs-keys', textContent: 'Ctrl+S save · Ctrl+Enter run' });
            const stats = el('div', { className: 'vs-stats', hidden: true });
            const liveText = el('div', { className: 'vs-live-text' });
            const liveBtn = createButton({ text: 'Start live', variant: 'outline', size: 'xs', className: 'vs-live-btn', onClick: () => toggleLive() });
            const liveRow = el('div', 'vs-live', liveText, liveBtn.el);
            liveRow.hidden = !algo;
            body.append(
                el('div', 'vela-script', el('div', 'vs-head', title, dirty, el('span', 'vs-spacer'), run.el, save.el), editorHost, el('div', 'vs-foot', status, backtest.el, keys), stats, liveRow),
            );
            const editor = createCodeEditor(editorHost, {
                doc: '',
                onChange: (text) => {
                    scriptStore.setDraft(current.id, text === current.source ? undefined : text);
                    render();
                },
                onSave: () => saveCurrent(),
                onRun: () => void runCurrent(),
            });
            const menu = new DropdownMenu({
                trigger: title,
                host: ctx.host,
                items: [],
                minWidth: '240px',
                onSelect: (id) => onMenu(id),
                onFavorite: (id, on) => scriptStore.setFavorite(id.slice('open:'.length), on),
            });

            const setStatus = (text: string, kind: 'info' | 'error' = 'info') => {
                status.textContent = text;
                status.dataset.kind = kind;
            };
            const text = () => editor.getDoc();
            const isDirty = () => text() !== current.source;

            const render = () => {
                titleText.textContent = current.name || 'Untitled script';
                dirty.hidden = !isDirty();
                save.setDisabled(!isDirty());
                run.setText(chart && scriptOnChart(ctx, current.id) ? 'Update on chart' : 'Add to chart');
                run.setDisabled(!chart || busy);
                backtest.el.hidden = !isStrategy(text());
                menu.setItems(menuItems());
                renderLive();
            };

            const menuItems = (): MenuItemDescriptor[] => [
                ...scriptStore.list().map((s) => ({ id: `open:${s.id}`, label: s.name || 'Untitled script', checked: s.id === current.id, favorite: !!s.favorite })),
                { id: 'new:indicator', label: 'New indicator', icon: 'plus', separatorBefore: true },
                { id: 'new:strategy', label: 'New strategy', icon: 'plus' },
                { id: 'rename', label: 'Rename…', separatorBefore: true },
                { id: 'delete', label: 'Delete…' },
            ];

            const show = (script: SavedScript) => {
                current = script;
                editor.setDoc(scriptStore.draft(script.id) ?? script.source);
                setStatus('');
                render();
                renderStats();
            };
            const create = (kind: keyof typeof TEMPLATES, named = true) => {
                const script = { id: crypto.randomUUID(), name: kind === 'strategy' ? 'Untitled strategy' : 'Untitled script', source: TEMPLATES[kind] };
                scriptStore.save(script);
                show(scriptStore.get(script.id)!);
                if (named) startRename();
            };
            const onMenu = (id: string) => {
                if (id.startsWith('open:')) {
                    const script = scriptStore.get(id.slice('open:'.length));
                    if (script) show(script);
                } else if (id === 'new:indicator' || id === 'new:strategy') create(id === 'new:strategy' ? 'strategy' : 'indicator');
                else if (id === 'rename') startRename();
                else if (id === 'delete') confirmDelete(ctx.host, current);
            };

            /** A dialog, not an inline field: the menu that asks for it takes the focus back as it closes. */
            const startRename = () => {
                const id = current.id;
                const input = createInput({ placeholder: 'Script name', fill: true });
                input.input.value = current.name;
                const { submit } = modal(ctx.host, 'Rename script', [input.el], {
                    text: 'Rename',
                    run: () => {
                        const name = input.input.value.trim();
                        if (!name) {
                            input.input.focus();
                            return false;
                        }
                        scriptStore.rename(id, name);
                    },
                });
                input.input.addEventListener('keydown', (e) => {
                    if (e.key === 'Enter') submit();
                });
                setTimeout(() => input.input.select(), 0);
            };
            const saveCurrent = () => {
                if (!isDirty()) return;
                scriptStore.save({ ...current, source: text() });
                setStatus('Saved.');
            };

            /** What runs is what is saved: the button saves first. */
            const runCurrent = async () => {
                if (!chart || busy) return;
                saveCurrent();
                busy = true;
                editor.markLine(null);
                setStatus('Running…');
                render();
                const { error, updated } = await runOnChart(ctx, current);
                busy = false;
                if (error) {
                    setStatus(error.message, 'error');
                    const line = /^Line (\d+):/.exec(error.message);
                    if (line) editor.markLine(Number(line[1]));
                } else setStatus(updated ? 'Updated on the chart.' : 'Added to the chart.');
                render();
                renderStats();
            };

            /** The backtest of the script on the chart in front, when it is a strategy. */
            const renderStats = () => {
                const handle = chart ? scriptOnChart(ctx, current.id) : undefined;
                if (!handle) {
                    stats.hidden = true;
                    return;
                }
                const shown = current;
                void handle.context(['strategy']).then((c) => {
                    if (shown !== current) return;
                    const st = c?.strategy;
                    if (!st) {
                        stats.hidden = true;
                        return;
                    }
                    const trades = st.wins + st.losses + st.even;
                    const pf = st.grossLoss > 0 ? (st.grossProfit / st.grossLoss).toFixed(2) : '–';
                    const win = trades ? `${Math.round((st.wins / trades) * 100)}%` : '–';
                    const dd = st.initialCapital ? `${((st.maxDrawdown / st.initialCapital) * 100).toFixed(1)}%` : '–';
                    const net = `${st.netPnl >= 0 ? '+' : ''}${st.netPnl.toFixed(2)}`;
                    stats.replaceChildren('On the chart: net ', el('b', { textContent: net }), ` · ${trades} trades · win ${win} · PF ${pf} · max DD ${dd}`);
                    stats.hidden = false;
                });
            };

            const openBacktest = () => {
                saveCurrent();
                ctx.togglePanel(BACKTEST_PANEL_ID, true);
                scriptStore.openBacktest(current.id);
            };

            const renderLive = () => {
                if (!algo) return;
                const state = algo.list().find((l) => l.strategy.id === current.id);
                liveBtn.setText(armed ? 'Confirm start' : state ? 'Stop live' : 'Start live');
                liveBtn.el.toggleAttribute('data-armed', !!armed);
                liveBtn.setDisabled(!state && !chart);
                liveRow.hidden = !state && !isStrategy(current.source);
                liveText.dataset.kind = state?.error ? 'error' : 'info';
                if (!state) {
                    liveText.textContent = algo.connected ? 'Not running live.' : 'ZentraAlgo is not connected in MetaTrader 5.';
                    return;
                }
                const s = state.strategy;
                const sent = state.sent;
                const wish = !sent ? 'waiting for a closed bar' : sent.want.side === 'flat' || sent.spent ? (sent.spent ? 'flat, waiting for a new signal' : 'flat') : `${sent.want.side} ${sent.want.volume}`;
                const stale = s.source !== current.source ? ' · edits apply after Stop and Start' : '';
                liveText.textContent = state.error
                    ? `Live on ${s.symbol} · ${state.error}`
                    : `Live on ${s.symbol} ${s.timeframe} · magic ${s.magic} · ${wish}${algo.connected ? '' : ' · EA offline'}${stale}`;
            };
            const toggleLive = () => {
                if (!algo) return;
                const state = algo.list().find((l) => l.strategy.id === current.id);
                if (state) {
                    algo.stop(current.id);
                    return;
                }
                if (!chart) return;
                // Live trades real money: the first press only arms the button.
                if (!armed) {
                    armed = setTimeout(() => {
                        armed = null;
                        renderLive();
                    }, 3000);
                    renderLive();
                    return;
                }
                clearTimeout(armed);
                armed = null;
                algo.start({
                    id: current.id,
                    name: current.name,
                    source: current.source,
                    symbol: chartSymbol(chart),
                    timeframe: chart.market.timeframe ?? '60',
                    magic: algo.freeMagic(),
                    inputs: scriptOnChart(ctx, current.id)?.inputValues() ?? {},
                });
            };

            /** A request from the Indicators dialog: a saved script, or a new one with null. */
            const take = (req: { id: string | null } | undefined): boolean => {
                if (!req) return false;
                const script = req.id === null ? undefined : scriptStore.get(req.id);
                if (script) show(script);
                else create('indicator');
                return true;
            };
            if (!take(scriptStore.takeOpen())) {
                const first = scriptStore.list()[0];
                if (first) show(first);
                else {
                    // A first visit starts on the example indicator, saved so it is listed.
                    const script = { id: crypto.randomUUID(), name: 'My EMA', source: TEMPLATES.indicator };
                    scriptStore.save(script);
                    show(scriptStore.get(script.id)!);
                }
            }
            // Listen once a script is shown: the runner reports at once, and the first save above reports too.
            const offAlgo = algo?.on(renderLive);
            const offOpen = scriptStore.onOpen(() => take(scriptStore.takeOpen()));
            const offStore = scriptStore.on(() => {
                // Deleted (here, in the dialog or in another window): show what is left.
                const now = scriptStore.get(current.id);
                if (!now) {
                    const next = scriptStore.list()[0];
                    if (next) show(next);
                    else create('indicator', false);
                    return;
                }
                current = now;
                render();
            });

            return {
                onChart(next) {
                    chart = next;
                    render();
                    renderStats();
                },
                onOpen: () => render(),
                destroy() {
                    offAlgo?.();
                    offOpen();
                    offStore();
                    menu.destroy();
                    editor.destroy();
                },
            };
        },
    });
}
