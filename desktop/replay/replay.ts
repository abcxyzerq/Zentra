import { iconMarkup, registerIcon, registerRendererLayer, registerWidgetAction, registerWidgetAttachment, type RendererLayerArgs } from '../../src/plugin';
import type { VelaWorkspace, WorkspaceWidgetContext } from '../../src/workspace';
import type { KeyBindingDescriptor, KeymapManager } from '../../src/ui/keymap';
import { injectStyles } from '../../src/ui';
import type { Vela } from '../../src/Vela';
import { timeframeMs } from '../../src/widget/timeframe';
import { createButton, type ButtonHandle } from '@luxalgo/vela-ui/button';
import { createSlider, type SliderHandle } from '@luxalgo/vela-ui/slider';
import { DropdownMenu } from '@luxalgo/vela-ui/dropdown-menu';
import { LIVE_BAR_EASE_DEFAULT_MS } from '../../src/core/options';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { createInput } from '@luxalgo/vela-ui/input';
import { fromLocalInput, nextDay, nextSessionOpen, nextWeek, toLocalInput, type SessionId } from './sessions';
import { REPLAY_OPEN_ATTR, followReplay } from './replay-account';
import type { TradeRouter } from '../trading/trade-route';

const ACTION_ID = 'desktop.replay';

/** Playback speeds: the label and the delay between two bars. */
const SPEEDS: ReadonlyArray<readonly [string, number]> = [0.1, 0.25, 0.5, 1, 2, 3, 5, 10, 20, 50, 100].map((x) => [`${x}x`, Math.round(1000 / x)] as const);
const DEFAULT_SPEED = 1_000;

/** Update intervals: how much time one step of Play or Forward adds. A chart on a coarser
 *  timeframe builds each bar from the interval's bars; Auto reveals whole bars. */
const INTERVALS: ReadonlyArray<readonly [string, string]> = [
    ['1', '1m'],
    ['3', '3m'],
    ['5', '5m'],
    ['10', '10m'],
    ['15', '15m'],
    ['30', '30m'],
    ['60', '1h'],
    ['240', '4h'],
    ['D', '1D'],
    ['auto', 'Auto'],
];
/** The picked interval, kept for the app's run: every replay opens on the last one picked. The
 *  first opens on the finest, so a chart's forming candle grows minute by minute. */
let updateInterval = '1';
/** How dark the bars after the picked one go while picking; a rewind darkens them fully. */
const PICK_SHADE = 0.6;
const PICK_LINE_PX = 2;
const REWIND_MS = 650;

type Coords = RendererLayerArgs['coords'];
/** Each chart's latest geometry, by its cell element, as its pick layer last painted it. */
const geometry = new WeakMap<Element, Coords>();
/** A rewind running on a chart: the bar it ends on, and how far it has gone (0..1). */
const rewinds = new WeakMap<Element, { time: number; progress: number }>();

/** Re-run a still chart's layers. shortcut: no public repaint call exists; re-applying the
 *  unchanged highlights is the narrowest public way. Replace it once one exists. */
const repaint = (chart: Vela): void => void chart.renderer.set('highlights', chart.renderer.get('highlights'));

const GOTO: ReadonlyArray<{ id: string; label: string; separatorBefore?: boolean }> = [
    { id: 'session', label: 'Next session' },
    { id: 'asia', label: 'Next Asian session' },
    { id: 'london', label: 'Next London session' },
    { id: 'newyork', label: 'Next New York session' },
    { id: 'day', label: 'Next day', separatorBefore: true },
    { id: 'week', label: 'Next week' },
    { id: 'custom', label: 'Date and time…', separatorBefore: true },
];

const S = (body: string): string =>
    `<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

const STYLE_ID = 'desktop-replay-style';
const STYLE = `
.vr-bar { container-type:inline-size; display:flex; align-items:center; justify-content:center; gap:4px; padding:4px 10px; min-height:40px; box-sizing:border-box; background:var(--vela-surface); border-top:1px solid var(--vela-border); color:var(--vela-fg); font:12px/1.3 var(--vela-font, sans-serif); font-variant-numeric:tabular-nums; }
.vr-group { display:flex; align-items:center; gap:2px; }
.vr-sep { width:1px; height:20px; margin:0 6px; background:var(--vela-border); flex:none; }
.vr-select[aria-pressed=true] { background:color-mix(in srgb, var(--vela-accent) 18%, transparent); color:var(--vela-accent); }
.vr-play[data-playing=true] { color:var(--vela-accent); }
.vr-speed { min-width:52px; justify-content:center; }
.vr-speed-slider { width:72px; flex:none; margin:0 6px; }
.vr-speed-value { min-width:36px; color:var(--vela-fg-muted); white-space:nowrap; }
.vr-scrub { flex:1 1 260px; max-width:420px; min-width:64px; padding:0 8px; }
.vr-time { flex:none; font-family:var(--vd-mono, inherit); text-align:center; color:var(--vela-fg-bright); font-weight:500; white-space:nowrap; }
.vr-left { color:var(--vela-fg-muted); white-space:nowrap; min-width:64px; }
.vr-hint { color:var(--vela-fg-muted); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; min-width:0; }
.vr-close { margin-left:auto; }
/* A narrow strip keeps the controls and the replay time: the counts go first, then the labels. */
@container (max-width: 980px) { .vr-left { display:none; } }
@container (max-width: 860px) { .vr-label { font-size:0; gap:0; } .vr-label svg { width:16px; height:16px; } }
@container (max-width: 720px) { .vr-speed-value { display:none; } .vr-sep { margin:0 2px; } }
[data-replay-picking] canvas { cursor:col-resize !important; }
`;

/** The open replay of each workspace, by its host: every tab replays on its own. */
const openReplays = new WeakMap<HTMLElement, () => void>();
/** What a shortcut can do to the open replay of a workspace, by its host. */
type ReplayCommand = 'play' | 'step' | 'select' | 'faster' | 'slower';
const commands = new WeakMap<HTMLElement, (command: ReplayCommand) => void>();
/** Each workspace's shortcuts, by its host: the strip's tooltips name the keys bound now. */
const keymaps = new WeakMap<HTMLElement, KeymapManager>();
let tradeRouter: TradeRouter | null = null;

/** `label` with the keys bound to shortcut `id` in the workspace at `host`, as a tooltip shows them. */
function keysHint(host: HTMLElement, id: string, label: string): string {
    const keys = keymaps.get(host)?.bindings().find((b) => b.id === id)?.display ?? [];
    return keys.length ? `${label} (${keys.join(', ')})` : label;
}

/** Opens or closes the replay of the workspace `ctx` acts on. */
function toggleReplay(ctx: WorkspaceWidgetContext): void {
    const close = openReplays.get(ctx.host);
    if (close) close();
    else if (tradeRouter) openReplay(ctx, tradeRouter);
}

/** The replay's shortcuts for `workspace`, each a binding its keymap takes and the user can rebind. */
export function replayShortcuts(workspace: VelaWorkspace): KeyBindingDescriptor[] {
    keymaps.set(workspace.root, workspace.keymap);
    const category = 'Replay';
    const open = (): boolean => commands.has(workspace.root);
    const run = (command: ReplayCommand) => (): void => commands.get(workspace.root)?.(command);
    return [
        { id: 'desktop.replay.toggle', keys: 'alt+shift+r', label: 'Open or close replay', category, run: () => toggleReplay(workspace.context()) },
        { id: 'desktop.replay.play', keys: ['alt+1', 'shift+arrowdown'], label: 'Play or pause', category, when: open, run: run('play') },
        { id: 'desktop.replay.step', keys: ['ctrl+space', 'shift+arrowright'], label: 'Forward one update', category, when: open, run: run('step') },
        { id: 'desktop.replay.select', keys: 'alt+2', label: 'Select bar', category, when: open, run: run('select') },
        { id: 'desktop.replay.faster', keys: 'alt+arrowup', label: 'Faster', category, when: open, run: run('faster') },
        { id: 'desktop.replay.slower', keys: 'alt+arrowdown', label: 'Slower', category, when: open, run: run('slower') },
    ];
}

/**
 * Bar replay for the whole workspace, as a strip above the bottom bar: pick a start bar on
 * any chart, then step, play at a chosen speed, or drag the scrubber to jump. Every chart in
 * the layout replays on one clock.
 */
export function registerReplay(router: TradeRouter): void {
    tradeRouter = router;
    registerIcon('desktop-replay-select', S('<path d="M8 2v12"/><path d="M5 5 2.5 8 5 11"/><path d="M11 5l2.5 3L11 11"/>'));
    registerIcon('desktop-replay-play', S('<path d="M5 3.2v9.6L12.6 8z" fill="currentColor"/>'));
    registerIcon('desktop-replay-pause', S('<path d="M5.2 3.5v9M10.8 3.5v9" stroke-width="2"/>'));
    registerIcon('desktop-replay-step', S('<path d="M3.5 3.6v8.8L10 8z" fill="currentColor"/><path d="M12.5 3.5v9" stroke-width="1.6"/>'));
    registerIcon('desktop-replay-live', S('<path d="M2.5 3.6v8.8L8 8z" fill="currentColor"/><path d="M8 3.6v8.8L13.5 8z" fill="currentColor"/>'));

    registerIcon('desktop-replay-goto', S('<path d="M2.5 8h8.5"/><path d="M8 4.5 11.5 8 8 11.5"/><path d="M13.5 3.5v9"/>'));

    // While picking: a bold line on the bar under the pointer, the bars after it dimmed. During a
    // rewind: the line rides the picked bar to its place while the bars after it fade out.
    registerRendererLayer({
        id: 'desktop.replay-pick',
        repaintOnCursor: true,
        create() {
            let canvas: HTMLCanvasElement | null = null;
            let rewinding = false;
            return {
                mount(c) {
                    canvas = c;
                },
                animating: () => rewinding,
                render(args) {
                    const g = canvas?.getContext('2d');
                    if (!canvas || !g) return;
                    g.setTransform(1, 0, 0, 1, 0, 0);
                    g.clearRect(0, 0, canvas.width, canvas.height);
                    const cell = canvas.closest('[data-cell-id]');
                    if (cell) geometry.set(cell, args.coords);
                    const rewind = cell ? rewinds.get(cell) : undefined;
                    rewinding = rewind != null;
                    const c = args.coords;
                    const half = c.pxPerBar() / 2;
                    let x: number | null = null;
                    if (rewind) x = c.timeToX(rewind.time) + half;
                    else if (args.cursor && canvas.closest('[data-replay-picking]')) {
                        const at = Math.min(c.barCount - 1, Math.round(c.xToLogical(args.cursor.x)));
                        if (at >= 0) x = c.logicalToX(at) + half;
                    }
                    if (x == null) return;
                    const dpr = c.dpr || 1;
                    const w = canvas.width / dpr;
                    const h = canvas.height / dpr;
                    g.setTransform(dpr, 0, 0, dpr, 0, 0);
                    g.globalAlpha = rewind ? PICK_SHADE + (1 - PICK_SHADE) * rewind.progress : PICK_SHADE;
                    g.fillStyle = args.theme.background;
                    g.fillRect(x, 0, Math.max(0, w - x), h);
                    g.globalAlpha = 1;
                    g.fillStyle = getComputedStyle(canvas).getPropertyValue('--vela-accent').trim() || '#2962ff';
                    g.fillRect(Math.round(x - PICK_LINE_PX / 2), 0, PICK_LINE_PX, h);
                },
            };
        },
    });

    registerWidgetAction({
        id: ACTION_ID,
        target: 'topbar',
        align: 'left',
        label: 'Replay',
        icon: 'replay',
        run: (context) => toggleReplay(context as WorkspaceWidgetContext),
    });
    // A tab closing with its strip open: its demo account, quote watches and keys go with it.
    registerWidgetAttachment({ id: ACTION_ID, mount: (ctx) => () => openReplays.get(ctx.host)?.() });
}

/** Glide `chart` so the bar at `time` moves to where the replay will show it last, while the
 *  bars after it fade out; resolves when the glide ends. Instant with reduced motion. */
function rewind(ctx: WorkspaceWidgetContext, cellId: string, chart: Vela, time: number): Promise<void> {
    const cell = [...ctx.host.querySelectorAll<HTMLElement>('[data-cell-id]')].find((el) => el.dataset.cellId === cellId);
    const c = cell ? geometry.get(cell) : undefined;
    if (!cell || !c || c.barCount === 0 || matchMedia('(prefers-reduced-motion: reduce)').matches) return Promise.resolve();
    const margin = (chart.renderer.getConfig?.() as { margins?: { right?: number } } | undefined)?.margins?.right ?? 10;
    // The replay shows the picked bar last, `margin` bars from the right edge: that right edge,
    // counted in the bars on screen now, is this right offset.
    const from = c.getViewport().rightOffset;
    const to = Math.round(c.timeToLogical(time)) + margin - (c.barCount - 1);
    const perView = c.width / c.pxPerBar();
    const state = { time, progress: 0 };
    rewinds.set(cell, state);
    let applied = from;
    return new Promise<void>((resolve) => {
        const t0 = performance.now();
        let done = false;
        const step = (p: number): void => {
            if (done) return;
            state.progress = 1 - (1 - p) ** 3;
            const want = from + (to - from) * state.progress;
            if (perView > 0) chart.panBy((want - applied) / perView);
            applied = want;
            repaint(chart);
            if (p < 1) return void requestAnimationFrame((now) => step(Math.min(1, (now - t0) / REWIND_MS)));
            done = true;
            clearTimeout(guard);
            resolve();
        };
        // Frames stop in a hidden window: the replay must still start, at the glide's end.
        const guard = setTimeout(() => step(1), REWIND_MS + 250);
        step(0);
    });
}

/** Ends a rewind's fade once the replay hides the bars it covered. */
function endRewind(ctx: WorkspaceWidgetContext): void {
    for (const cell of ctx.host.querySelectorAll('[data-cell-id]')) rewinds.delete(cell);
    for (const cell of ctx.cells) repaint(cell.chart);
}

/** The time zone the charts' time axis reads in. */
function zoneOf(ctx: WorkspaceWidgetContext): string {
    const zone = (ctx.chart.renderer.getConfig?.() as { timeScale?: { timezone?: string } } | undefined)?.timeScale?.timezone;
    if (!zone || zone === 'exchange') return 'UTC';
    try {
        new Intl.DateTimeFormat(undefined, { timeZone: zone });
        return zone;
    } catch {
        return 'UTC';
    }
}

function openReplay(ctx: WorkspaceWidgetContext, router: TradeRouter): void {
    if (!ctx.replay.bounds) {
        ctx.toast('Replay needs loaded chart history.', 'error');
        return;
    }
    let closeReplay: (() => void) | null = null;
    const doc = ctx.host.ownerDocument;
    injectStyles(STYLE_ID, STYLE, doc);
    const replay = ctx.replay;
    let speed = replay.state.intervalMs || DEFAULT_SPEED;
    let picking = false;
    let pickOffs: Array<() => void> = [];
    let scrubbing = false;

    const bar = doc.createElement('div');
    bar.className = 'vr-bar';
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', 'Bar replay');

    const iconButton = (icon: string, label: string, onClick: () => void, className = ''): ButtonHandle => {
        const b = createButton({ icon, label, variant: 'ghost', size: 'icon-sm', onClick });
        b.el.title = label;
        if (className) b.el.classList.add(className);
        return b;
    };

    const select = createButton({ icon: 'desktop-replay-select', text: 'Select bar', variant: 'ghost', size: 'sm', onClick: () => (picking ? stopPicking() : startPicking()) });
    select.el.classList.add('vr-select', 'vr-label');
    select.el.title = 'Pick the bar to replay from (Esc cancels)';
    const play = iconButton('desktop-replay-play', 'Play', () => togglePlay(), 'vr-play');
    const step = iconButton('desktop-replay-step', 'Forward one update', () => stepOnce());
    step.el.title = keysHint(ctx.host, 'desktop.replay.step', 'Forward one update');
    const intervalBtn = createButton({ text: intervalLabel(), iconEnd: 'chevron-up', variant: 'ghost', size: 'sm', onClick: () => openIntervalMenu() });
    intervalBtn.el.classList.add('vr-speed');
    intervalBtn.el.title = 'Update interval: the time each step of Play or Forward adds to the chart';
    const speedValue = doc.createElement('span');
    speedValue.className = 'vr-speed-value';
    speedValue.textContent = labelOf(speed);
    const speedSlider = createSlider({
        min: 0,
        max: SPEEDS.length - 1,
        defaultValue: speedIndex(speed),
        label: 'Replay speed',
        valueText: (i) => SPEEDS[i]?.[0] ?? '',
        className: 'vr-speed-slider',
        onValueChange: (i) => setSpeed(SPEEDS[i]![1]),
    });
    speedSlider.el.title = 'Replay speed';
    const gotoBtn = createButton({ icon: 'desktop-replay-goto', text: 'Go to', iconEnd: 'chevron-down', variant: 'ghost', size: 'sm', onClick: () => openGotoMenu() });
    gotoBtn.el.title = 'Jump to the next session, day or week, or to a date and time';
    gotoBtn.el.classList.add('vr-label');
    const live = iconButton('desktop-replay-live', 'Jump to real time', () => closeReplay?.());
    const close = iconButton('close', 'Close replay', () => closeReplay?.(), 'vr-close');

    const time = doc.createElement('span');
    time.className = 'vr-time';
    const left = doc.createElement('span');
    left.className = 'vr-left';
    const hint = doc.createElement('span');
    hint.className = 'vr-hint';

    const scrubWrap = doc.createElement('div');
    scrubWrap.className = 'vr-scrub';
    let slider: SliderHandle | null = null;
    let span: { first: number; last: number } | null = null;
    /** The scrubber spans the replayable history, and a slider's range is fixed: a new one
     *  replaces it when that history changes (older bars loaded, another timeframe, symbol or
     *  active chart). */
    const syncSlider = (b: { first: number; last: number } | null): SliderHandle => {
        if (slider && (!b || (b.first === span?.first && b.last === span.last))) return slider;
        slider?.destroy();
        span = b;
        slider = createSlider({
            min: b?.first ?? 0,
            max: b?.last ?? 1,
            defaultValue: b?.last ?? 1,
            label: 'Replay position',
            valueText: (v) => formatTime(ctx, v),
            onValueChange: (v) => {
                scrubbing = true;
                time.textContent = formatTime(ctx, v);
            },
            onValueCommit: (v) => {
                scrubbing = false;
                // A press on the thumb that moves nothing is not a seek: one would pause the replay and reload its indicators.
                if (v !== replay.state.cursorTime) seek(v);
            },
        });
        scrubWrap.replaceChildren(slider.el);
        return slider;
    };

    const sep = (): HTMLElement => {
        const s = doc.createElement('span');
        s.className = 'vr-sep';
        return s;
    };
    const group = (...els: HTMLElement[]): HTMLElement => {
        const g = doc.createElement('div');
        g.className = 'vr-group';
        g.append(...els);
        return g;
    };
    bar.append(group(select.el), sep(), group(play.el, intervalBtn.el, step.el, speedSlider.el, speedValue, gotoBtn.el), sep(), scrubWrap, time, left, hint, sep(), group(live.el, close.el));

    // Trading on the replay: a session on a fresh demo account per start bar picked.
    const paper = followReplay(ctx, router);

    let gotoMenu: DropdownMenu | null = null;
    const openGotoMenu = (): void => {
        gotoMenu ??= new DropdownMenu({ host: ctx.host, items: [], onSelect: (id) => goTo(id) });
        gotoMenu.setItems(GOTO.map((g) => ({ ...g })));
        const r = gotoBtn.el.getBoundingClientRect();
        gotoMenu.openAt(r.left, r.top - 4);
    };
    /** Moves the replay to just before `target`, so the bar opening there is the next one shown. */
    const jump = (target: number): void => {
        const b = replay.bounds;
        if (b && target > b.last) {
            ctx.toast('That time is past the loaded history.', 'info');
            return;
        }
        stopPicking();
        seek(target - 1);
    };
    const goTo = (id: string): void => {
        const zone = zoneOf(ctx);
        const from = replay.state.cursorTime ?? replay.bounds?.last ?? Date.now();
        if (id === 'custom') return askTime(ctx, toLocalInput(from, zone), zone, jump);
        const target = id === 'day' ? nextDay(from, zone) : id === 'week' ? nextWeek(from, zone) : nextSessionOpen(from, id === 'session' ? undefined : (id as SessionId));
        jump(target);
    };

    let intervalMenu: DropdownMenu | null = null;
    const openIntervalMenu = (): void => {
        intervalMenu ??= new DropdownMenu({
            host: ctx.host,
            items: [],
            checkmarks: true,
            onSelect: (id) => {
                updateInterval = id;
                intervalBtn.setText(intervalLabel());
                applyInterval();
            },
        });
        // Only an interval finer than some chart's timeframe splits bars.
        const tf = Math.max(...ctx.cells.map((cell) => timeframeMs(cell.chart.market.timeframe ?? '')));
        intervalMenu.setItems(INTERVALS.map(([id, label]) => ({ id, label, checked: id === updateInterval, disabled: id !== 'auto' && !(timeframeMs(id) < tf), separatorBefore: id === 'auto' })));
        const r = intervalBtn.el.getBoundingClientRect();
        intervalMenu.openAt(r.left, r.top - 4);
    };
    const applyInterval = (): void => void replay.setUpdateInterval(updateInterval === 'auto' ? null : updateInterval);

    const setSpeed = (ms: number): void => {
        if (ms === speed) return;
        speed = ms;
        speedValue.textContent = labelOf(speed);
        speedSlider.setValue(speedIndex(speed));
        if (replay.state.playing) replay.play(speed);
    };
    /** One step along the speed list: `by` 1 is faster (a shorter delay). */
    const nudgeSpeed = (by: 1 | -1): void => {
        const i = Math.min(SPEEDS.length - 1, Math.max(0, speedIndex(speed) + by));
        setSpeed(SPEEDS[i]![1]);
    };

    /** While playing, the forming candle glides from one update to the next, settling well
     *  before the next is due; paused, each chart gets its own setting back. */
    const ownGlide = new Map<Vela, number>();
    let glideMs = -1;
    const syncGlide = (playing: boolean): void => {
        const ms = playing ? Math.min(LIVE_BAR_EASE_DEFAULT_MS, speed / 4) : -1;
        if (ms === glideMs) return;
        glideMs = ms;
        const charts = ctx.cells.map((cell) => cell.chart);
        if (ms < 0) {
            for (const [chart, own] of ownGlide) if (charts.includes(chart)) chart.renderer.set('animLiveBar', own);
            ownGlide.clear();
            return;
        }
        for (const chart of charts) {
            if (!ownGlide.has(chart)) ownGlide.set(chart, Number(chart.renderer.get('animLiveBar')) || 0);
            chart.renderer.set('animLiveBar', ms);
        }
    };

    const seek = (from: number): void => {
        // The demo account cannot follow the replay back in time: an earlier position starts it over.
        const at = replay.state.cursorTime;
        if (at != null && from < at) paper.restart();
        void replay.start({ from }).catch(() => ctx.toast('Could not start the replay there.', 'error'));
    };

    const startPicking = (): void => {
        picking = true;
        ctx.host.dataset.replayPicking = '';
        pickOffs = ctx.cells.map((cell) =>
            cell.chart.renderer.onClick((e) => {
                if (!picking || e.time == null) return;
                const from = e.time;
                stopPicking();
                // A new start bar is a new backtest: its trades go on a fresh demo account.
                paper.restart();
                void rewind(ctx, cell.id, cell.chart, from)
                    .then(() => replay.start({ from, cell: cell.id }))
                    .then(() => {
                        if (!replay.state.active) ctx.toast('Pick a bar before the latest one.', 'info');
                    })
                    .catch(() => ctx.toast('Could not start the replay there.', 'error'))
                    .finally(() => endRewind(ctx));
            }),
        );
        refresh();
    };
    const stopPicking = (): void => {
        picking = false;
        delete ctx.host.dataset.replayPicking;
        pickOffs.forEach((off) => off());
        pickOffs = [];
        refresh();
    };

    const togglePlay = (): void => {
        if (!replay.state.active) return;
        if (replay.state.playing) replay.pause();
        else replay.play(speed);
    };
    const stepOnce = (): void => {
        if (!replay.state.active) return;
        replay.pause();
        replay.stepUpdate();
    };

    const refresh = (): void => {
        const s = replay.state;
        syncGlide(s.playing);
        select.setPressed(picking);
        select.el.setAttribute('aria-pressed', String(picking));
        if (play.el.dataset.playing !== String(s.playing)) {
            play.el.dataset.playing = String(s.playing);
            const label = s.playing ? 'Pause' : 'Play';
            play.setText(label);
            play.el.title = keysHint(ctx.host, 'desktop.replay.play', label);
            const icon = iconMarkup(s.playing ? 'desktop-replay-pause' : 'desktop-replay-play');
            const svg = play.el.querySelector('svg');
            if (icon && svg) svg.outerHTML = icon;
        }
        play.setDisabled(!s.active);
        step.setDisabled(!s.active || s.remaining === 0);
        const b = replay.bounds;
        // Not under a drag: replacing the slider would drop it.
        const scrub = scrubbing && slider ? slider : syncSlider(b);
        scrub.setDisabled(!s.active);
        if (s.active && s.cursorTime != null && !scrubbing) scrub.setValue(s.cursorTime);
        else if (!s.active && b) scrub.setValue(b.last);
        time.textContent = s.cursorTime != null ? formatTime(ctx, s.cursorTime) : '';
        left.textContent = s.active ? `${s.remaining.toLocaleString()} bars left` : '';
        hint.textContent = picking ? 'Click a bar on the chart · Esc to cancel' : s.active ? '' : 'Select a bar to start';
        time.hidden = !s.active;
        left.hidden = !s.active;
        hint.hidden = hint.textContent === '';
    };

    const offs = (['replay:start', 'replay:step', 'replay:tick', 'replay:play', 'replay:pause', 'replay:end'] as const).map((event) => replay.on(event, refresh));
    const keydown = (e: KeyboardEvent): void => {
        // A replay in a tab behind the one in front keeps its strip but not the keys.
        if (isTyping(e) || !bar.checkVisibility({ visibilityProperty: true })) return;
        if (e.key === 'Escape' && picking) {
            e.preventDefault();
            stopPicking();
        }
    };
    doc.addEventListener('keydown', keydown, true);
    // Play, step, pick and speed keys are shortcuts the user can rebind (see `replayShortcuts`).
    commands.set(ctx.host, (command) => {
        if (command === 'play') togglePlay();
        else if (command === 'step') stepOnce();
        else if (command === 'select') (picking ? stopPicking : startPicking)();
        else nudgeSpeed(command === 'faster' ? 1 : -1);
    });

    const undock = ctx.dockStrip(bar);
    ctx.host.setAttribute(REPLAY_OPEN_ATTR, '');
    closeReplay = () => {
        closeReplay = null;
        openReplays.delete(ctx.host);
        commands.delete(ctx.host);
        stopPicking();
        offs.forEach((off) => off());
        doc.removeEventListener('keydown', keydown, true);
        speedSlider.destroy();
        syncGlide(false);
        intervalMenu?.destroy();
        gotoMenu?.destroy();
        slider?.destroy();
        // Even when not active: a start still loading older history would enter replay after the strip closed.
        replay.stop();
        paper.stop();
        replay.setUpdateInterval(null);
        undock();
        ctx.host.removeAttribute(REPLAY_OPEN_ATTR);
        ctx.togglePanel('desktop.account', false);
    };
    openReplays.set(ctx.host, closeReplay);
    applyInterval();
    refresh();
    startPicking();
}

/** A small dialog asking for a date and time in `zone`; `onGo` gets the time it names. */
function askTime(ctx: WorkspaceWidgetContext, initial: string, zone: string, onGo: (time: number) => void): void {
    const input = createInput({ fill: true });
    input.input.type = 'datetime-local';
    input.input.value = initial;
    const note = document.createElement('div');
    note.style.cssText = 'font-size:12px;color:var(--vela-fg-muted);';
    note.textContent = `In the chart's time zone (${zone}). The replay stops just before this time.`;
    let dialog: Dialog | null = null;
    const go = (): void => {
        const t = fromLocalInput(input.input.value, zone);
        if (t == null) return input.input.focus();
        dialog?.hide();
        onGo(t);
    };
    input.input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') go();
    });
    dialog = new Dialog({
        host: ctx.host,
        title: 'Go to',
        modal: true,
        content: (el) => {
            el.style.cssText = 'display:flex;flex-direction:column;gap:8px;min-width:300px;';
            el.append(input.el, note);
        },
        footer: (foot) => {
            foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
            foot.append(createButton({ text: 'Cancel', variant: 'ghost', onClick: () => dialog?.hide() }).el, createButton({ text: 'Go to', onClick: go }).el);
        },
        onOpenChange: (open) => {
            if (!open) queueMicrotask(() => dialog?.destroy());
        },
    });
    dialog.show();
    requestAnimationFrame(() => input.input.focus());
}

function intervalLabel(): string {
    return INTERVALS.find(([id]) => id === updateInterval)?.[1] ?? 'Auto';
}

/** Where `ms` sits on the speed list: the slowest speed at least as fast as it. */
function speedIndex(ms: number): number {
    const at = SPEEDS.findIndex(([, v]) => v <= ms);
    return at < 0 ? SPEEDS.length - 1 : at;
}

function labelOf(ms: number): string {
    return SPEEDS.find(([, v]) => v === ms)?.[0] ?? `${(1000 / ms).toFixed(1)}x`;
}

function isTyping(e: KeyboardEvent): boolean {
    const t = e.target as HTMLElement | null;
    return !!t && (t.isContentEditable || t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT');
}

/** The bar time in the chart's own time zone, as the time axis shows it. */
function formatTime(ctx: WorkspaceWidgetContext, ms: number): string {
    const zone = (ctx.chart.renderer.getConfig?.() as { timeScale?: { timezone?: string } } | undefined)?.timeScale?.timezone;
    const opts: Intl.DateTimeFormatOptions = { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' };
    try {
        return new Intl.DateTimeFormat(undefined, { ...opts, timeZone: zone && zone !== 'exchange' ? zone : 'UTC' }).format(ms);
    } catch {
        return new Intl.DateTimeFormat(undefined, { ...opts, timeZone: 'UTC' }).format(ms);
    }
}
