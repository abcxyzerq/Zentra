import { VelaWorkspace, type WorkspaceState } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import type { Mt5Provider } from '../../src/data/providers/mt5';
import type { ThemeId } from '../../src/core/options';
import { timeframeLabel } from '../../src/widget/timeframe';
import { desktopChartOptions } from '../shell/workspace';
import { onTabContent } from '../shell/layouts';
import { chartSymbol } from './trade-feed';

// The pictures the Telegram bot sends: a chart drawn off screen, so they never show what the user
// has on their own charts, and need no chart of the symbol open.

/** The picture's size in CSS pixels; the renderer draws it at the screen's pixel ratio. */
const WIDTH = 1280;
const HEIGHT = 720;
/** How long the bars may take to load before the picture is given up. */
const LOAD_TIMEOUT_MS = 20_000;
/** How long a preset's scripts may take to draw before the picture is taken without them. */
const SCRIPTS_TIMEOUT_MS = 20_000;
/** A restored preset adds its script indicators once the indicator list resolves, a moment after the bars. */
const SCRIPTS_SETTLE_MS = 500;

export interface ChartShot {
    photo: Blob;
    caption: string;
}

export interface PictureRequest {
    symbol: string;
    /** Omitted: the preset's timeframe, else one hour. */
    timeframe?: string;
    /** The look without a preset; a preset brings its own. */
    theme?: ThemeId;
    /** A saved layout preset's state: its active chart's indicators, their inputs and styles, and its theme. */
    preset?: unknown;
}

/** The timeframe a preset's chart was saved with: its active chart's, else its first's. */
export function presetTimeframe(state: unknown): string | undefined {
    const s = state as Partial<WorkspaceState> | null;
    const charts = Array.isArray(s?.charts) ? s.charts : [];
    return (charts.find((c) => c.id === s?.activeCellId) ?? charts[0])?.timeframe;
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** Resolves once every visible script indicator has drawn its first run, or `ms` has passed. */
async function scriptsDrawn(chart: Vela, ms: number): Promise<void> {
    const ran = new Set<string>();
    const off = chart.on('script:run', (run) => ran.add(run.id));
    const end = Date.now() + ms;
    await sleep(SCRIPTS_SETTLE_MS);
    while (Date.now() < end && !chart.indicators().every((h) => !h.source || !h.visible || ran.has(h.id))) await sleep(200);
    off();
}

/**
 * `symbol`'s chart at the default zoom as a PNG, with its status line. Without a
 * preset it shows the candles alone; with one, the preset's indicators and look. Null when the
 * symbol's bars do not load in time.
 */
export async function chartPicture(mt5: Mt5Provider, req: PictureRequest): Promise<ChartShot | null> {
    const timeframe = req.timeframe ?? presetTimeframe(req.preset) ?? '60';
    // The terminal's names are case-sensitive (USTECc) and the user types them any way.
    const bare = req.symbol.replace(/^[^:]*:/, '').toUpperCase();
    const listed = (await mt5.listSymbols().catch(() => [])).find((s) => s.ticker.toUpperCase() === bare)?.ticker;
    const symbol = listed ? `mt5:${listed}` : req.symbol;
    const host = document.createElement('div');
    // Laid out (canvases need a size) but off screen.
    host.style.cssText = `position:fixed;left:-10000px;top:0;width:${WIDTH}px;height:${HEIGHT}px;pointer-events:none;`;
    document.body.appendChild(host);
    const ws = new VelaWorkspace(host, {
        ...desktopChartOptions(mt5),
        ...(req.theme ? { theme: req.theme } : {}),
        layout: false,
        symbol,
        timeframe,
        live: false,
        volume: false,
        autofocus: false,
        bottombar: false,
        topbar: { left: [], right: [] },
    });
    try {
        if (req.preset != null) {
            const next = onTabContent(ws, req.preset) as Partial<WorkspaceState>;
            for (const chart of next.charts ?? []) chart.timeframe = timeframe;
            ws.applyState(next);
        }
        const chart = ws.chart;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const loaded = await Promise.race([chart.ready().then(() => true), new Promise<false>((r) => (timer = setTimeout(() => r(false), LOAD_TIMEOUT_MS)))]);
        clearTimeout(timer);
        // No visible range: no bars came (an unknown symbol, or a failed request).
        if (!loaded || !chart.getVisibleRange()) return null;
        await scriptsDrawn(chart, SCRIPTS_TIMEOUT_MS);
        // The picture carries the chart's status line: its symbol, icon and timeframe.
        const canvas = chart.renderer.screenshotCanvas();
        const photo = canvas && (await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/png')));
        return photo ? { photo, caption: `${chartSymbol(chart)} · ${timeframeLabel(timeframe)}` } : null;
    } finally {
        ws.destroy();
        host.remove();
    }
}
