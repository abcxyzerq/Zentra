import type { ChartCell, IndicatorTemplate, VelaWorkspace } from '../../src/workspace';
import { styleConfigPatch } from '../../src/workspace/sync';

/** The links that reach across windows: the main window's own switches for them decide. */
export const WINDOW_LINKS = ['symbol', 'timeframe', 'crosshair', 'style'] as const;
export type WindowLink = (typeof WINDOW_LINKS)[number];

/** What a pop-out shares with the tab it came from, both ways, whatever the sync switches say. */
export interface WindowPrefs {
    drawingFavorites: string[];
    timeframeFavorites: string[];
    symbolFavorites: string[];
    /** Absent from a window on an earlier build. */
    indicatorFavorites?: string[];
    indicatorTemplates: IndicatorTemplate[];
    drawingTemplates: VelaWorkspace['drawingTemplates'];
}

export type WindowMessage =
    | { kind: 'hello' }
    | { kind: 'prefs'; prefs: WindowPrefs }
    | { kind: 'links'; links: WindowLink[] }
    | { kind: 'symbol' | 'timeframe'; value: string }
    | { kind: 'style'; config: unknown }
    | { kind: 'crosshair'; time: number | null; price: number | null; symbol: string };

export type WindowPort = Pick<BroadcastChannel, 'postMessage' | 'addEventListener' | 'removeEventListener' | 'close'>;

/**
 * Link a workspace to the other windows on `port`. The starred drawing tools, timeframes and
 * symbols, the indicator templates and the drawing styles always travel, both ways. The main window's sync switches
 * decide what else does: it answers a pop-out's hello with them and sends them again when its
 * state changes.
 * Symbol, interval and style apply to the active chart (the main window's own links take them on
 * to its other charts); a crosshair shows as a ghost on every chart. A change applied from another
 * window is never sent back.
 */
export function linkWindow(ws: VelaWorkspace, port: WindowPort, role: 'main' | 'popout'): () => void {
    let links = new Set<WindowLink>();
    const on = (link: WindowLink): boolean => (role === 'main' ? !!ws.sync.get(link) : links.has(link));
    const post = (message: WindowMessage): void => {
        try {
            port.postMessage(message);
        } catch {
            /* a closed channel or a config that cannot be cloned drops the one message */
        }
    };
    const sendLinks = (): void => post({ kind: 'links', links: WINDOW_LINKS.filter(on) });
    /** Set while applying another window's lists, so the change events they raise are not sent back. */
    let applyingPrefs = false;
    const sendPrefs = (): void => {
        if (applyingPrefs) return;
        post({
            kind: 'prefs',
            prefs: {
                drawingFavorites: [...ws.drawingFavorites],
                timeframeFavorites: [...ws.timeframeFavorites],
                symbolFavorites: [...ws.symbolFavorites],
                indicatorFavorites: [...ws.indicatorFavorites],
                indicatorTemplates: [...ws.indicatorTemplates],
                drawingTemplates: ws.drawingTemplates,
            },
        });
    };
    // The market last sent or taken from another window: the active chart showing it is nothing new.
    const known = { symbol: ws.active.symbol, timeframe: ws.active.timeframe };
    let applyingStyle = false;
    const offs: Array<() => void> = [];

    const watch = (cell: ChartCell): void => {
        offs.push(
            cell.chart.renderer.onConfigChanged(() => {
                if (!applyingStyle && cell === ws.active && on('style')) post({ kind: 'style', config: cell.chart.renderer.getConfig() });
            }),
            cell.chart.renderer.onCrosshairMove((e) => {
                if (on('crosshair')) post({ kind: 'crosshair', time: e.time, price: e.paneKind === 'price' ? e.price : null, symbol: cell.symbol });
            }),
        );
    };
    for (const cell of ws.cells()) watch(cell);
    offs.push(
        ws.on('drawingFavorites:changed', sendPrefs),
        ws.on('timeframeFavorites:changed', sendPrefs),
        ws.on('symbolFavorites:changed', sendPrefs),
        ws.on('indicatorFavorites:changed', sendPrefs),
        ws.on('indicatorTemplates:changed', sendPrefs),
        ws.on('drawingTemplates:changed', sendPrefs),
        ws.on('cell:created', ({ id }) => {
            const cell = ws.cell(id);
            if (cell) watch(cell);
        }),
        // The state signal follows a market switch before its bars load, so a window waiting on data still follows.
        ws.on('state:changed', () => {
            for (const kind of ['symbol', 'timeframe'] as const) {
                const value = ws.active[kind];
                if (known[kind] === value || !on(kind)) continue;
                known[kind] = value;
                post({ kind, value });
            }
            if (role === 'main') sendLinks();
        }),
    );

    const ghost = (time: number | null, price: number | null, symbol: string): void => {
        for (const cell of ws.cells()) cell.chart.renderer.setExternalCrosshair(time, cell.symbol === symbol ? price : null);
    };
    const receive = (event: MessageEvent<WindowMessage>): void => {
        // A closed tab's workspace leaves the page; its link goes with it.
        if (!ws.root.isConnected) return dispose();
        const m = event.data;
        if (m.kind === 'hello') {
            if (role === 'main') {
                sendLinks();
                sendPrefs();
            }
            return;
        }
        if (m.kind === 'prefs') {
            applyingPrefs = true;
            try {
                ws.setDrawingFavorites(m.prefs.drawingFavorites);
                ws.setTimeframeFavorites(m.prefs.timeframeFavorites);
                ws.setSymbolFavorites(m.prefs.symbolFavorites);
                if (m.prefs.indicatorFavorites) ws.setIndicatorFavorites(m.prefs.indicatorFavorites);
                ws.setIndicatorTemplates(m.prefs.indicatorTemplates);
                // A window on an earlier build sends none.
                if (m.prefs.drawingTemplates) ws.setDrawingTemplates(m.prefs.drawingTemplates);
            } finally {
                applyingPrefs = false;
            }
            return;
        }
        if (m.kind === 'links') {
            if (role === 'main') return;
            links = new Set(m.links);
            if (!links.has('crosshair')) ghost(null, null, '');
            return;
        }
        if (!on(m.kind)) return;
        if (m.kind === 'crosshair') return ghost(m.time, m.price, m.symbol);
        const cell = ws.active;
        if (m.kind === 'style') {
            const patch = styleConfigPatch(m.config, cell.chart.renderer.getConfig());
            if (!patch) return;
            applyingStyle = true;
            try {
                cell.chart.renderer.applyConfig(patch);
            } finally {
                applyingStyle = false;
            }
            return;
        }
        if (cell[m.kind] === m.value) return;
        known[m.kind] = m.value;
        if (m.kind === 'symbol') cell.setSymbol(m.value);
        else cell.setTimeframe(m.value);
    };
    port.addEventListener('message', receive as EventListener);
    if (role === 'popout') post({ kind: 'hello' });

    let disposed = false;
    function dispose(): void {
        if (disposed) return;
        disposed = true;
        port.removeEventListener('message', receive as EventListener);
        for (const off of offs) off();
        port.close();
    }
    return dispose;
}
