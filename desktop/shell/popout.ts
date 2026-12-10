import { registerIcon, registerWidgetAction } from '../../src/plugin';
import { encodeState, layouts, type ChartState, type VelaWorkspace } from '../../src/workspace';
import { linkWindow } from './window-sync';
import { readJson, writeJson } from '../lib/storage';
import { tauri } from '../lib/tauri';

/** What the main window leaves for a pop-out to read on load, under {@link handoffKey}. */
export interface PopOutHandoff {
    channel: string;
    /** The tab's saved document with the one chart in it: the pop-out opens in the tab's theme,
     *  time zone, starred tools, timeframes and symbols, templates and tool settings. */
    state: string;
}
/** The pop-out's latest chart, sent whenever its state changes, so closing it hands the chart back. */
export interface PopOutChart {
    kind: 'chart';
    id: string;
    chart: ChartState;
}

export const handoffKey = (id: string): string => `vela-popout:${id}`;
export const GEOMETRY_KEY = 'vela-popout-geometry';
export const channelOf = (tabKey: string): string => `vela-window:${tabKey}`;

/** Opens `url` in a window of its own and reports when that window is gone. */
export type OpenWindow = (url: string, id: string, onClosed: () => void) => void;

function geometry(): { x?: number; y?: number; width: number; height: number } {
    // A missing or broken entry opens at the default size.
    const g = readJson(GEOMETRY_KEY) as { x: number; y: number; width: number; height: number } | null;
    return g && g.width > 200 && g.height > 150 ? g : { width: 960, height: 640 };
}

/** A Tauri window in the desktop app, a browser popup in the web build. */
export const openWindow: OpenWindow = (url, id, onClosed) => {
    const g = geometry();
    const Ctor = tauri()?.webviewWindow?.WebviewWindow;
    if (Ctor) {
        // At 640 and up the workspace keeps its desktop layout.
        const win = new Ctor(id, { url, title: 'Zentra', ...g, minWidth: 640, minHeight: 320 });
        void win.once('tauri://error', () => onClosed());
        void win.once('tauri://destroyed', () => onClosed());
        return;
    }
    const popup = window.open(url, id, `popup,width=${g.width},height=${g.height}${g.x != null ? `,left=${g.x},top=${g.y}` : ''}`);
    if (!popup) return onClosed();
    const timer = setInterval(() => {
        if (!popup.closed) return;
        clearInterval(timer);
        onClosed();
    }, 500);
};

interface Popped {
    cellId: string;
    /** Set when the chart left the layout: the layout it left and the one that took its place. */
    before?: string;
    after?: string;
    swappedWith?: string;
    chart: ChartState;
}

const tabKeys = new WeakMap<VelaWorkspace, string>();

/**
 * Link a tab's workspace to the windows popped out of it; the tab's key names their channel.
 * Returns the unlink, for when the tab closes: the open channel would keep its workspace alive.
 */
export function linkTab(ws: VelaWorkspace, tabKey: string): () => void {
    tabKeys.set(ws, tabKey);
    return linkWindow(ws, new BroadcastChannel(channelOf(tabKey)), 'main');
}

/**
 * Pop the active chart out into a window of its own. In a layout of several charts it leaves the
 * layout, which takes the layout with one chart fewer; closing its window brings it back as it was
 * left there. The only chart of a tab opens as a linked copy.
 */
export function popOut(ws: VelaWorkspace, tabKey: string, open: OpenWindow = openWindow): void {
    const cell = ws.active;
    const state = ws.getState();
    const chart = state.charts.find((c) => c.id === cell.id);
    if (!chart) return;
    // The tab's open side panel stays with the tab.
    const handed = encodeState({ ...state, layout: '1', activeCellId: chart.id, charts: [chart], panels: undefined });
    const id = `popout-${Date.now().toString(36)}`;
    const popped: Popped = { cellId: cell.id, chart };
    const cells = ws.cells();
    const smaller = layouts().find((l) => l.cells.length === cells.length - 1);
    if (smaller) {
        const last = cells[cells.length - 1]!;
        if (last.id !== cell.id) {
            ws.swapCells(cell.id, last.id);
            popped.swappedWith = last.id;
        }
        ws.setActiveCell(cells.find((c) => c.id !== cell.id)!.id);
        popped.before = ws.layout.id;
        ws.setLayout(smaller.id);
        popped.after = smaller.id;
    }
    const channel = new BroadcastChannel(channelOf(tabKey));
    channel.addEventListener('message', (e: MessageEvent<PopOutChart | { kind: string }>) => {
        if (e.data.kind === 'chart' && (e.data as PopOutChart).id === id) popped.chart = (e.data as PopOutChart).chart;
    });
    writeJson(handoffKey(id), { channel: channelOf(tabKey), state: handed } satisfies PopOutHandoff);
    open(`./popout.html?id=${id}`, id, () => {
        channel.close();
        localStorage.removeItem(handoffKey(id));
        if (popped.after) bringBack(ws, popped);
    });
}

function bringBack(ws: VelaWorkspace, popped: Popped): void {
    if (!ws.root.isConnected || ws.layout.id !== popped.after || !popped.before) return;
    ws.setLayout(popped.before);
    const cell = ws.cell(popped.cellId);
    if (!cell) return;
    if (popped.swappedWith && ws.cell(popped.swappedWith)) ws.swapCells(popped.cellId, popped.swappedWith);
    const { id: _, ...chart } = popped.chart;
    cell.rehydrate(chart);
}

/** The chart menu's "Pop out" row, acting on the tab in front. */
export function registerPopOut(active: () => VelaWorkspace | undefined): void {
    // A window with an arrow leaving its corner, drawn on the chrome icons' 16 grid.
    registerIcon(
        'desktop-pop-out',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">' +
            '<path d="M7 2.5H4a1.5 1.5 0 0 0-1.5 1.5v8A1.5 1.5 0 0 0 4 13.5h8a1.5 1.5 0 0 0 1.5-1.5V9"/><path d="M10 2.5h3.5V6M13.5 2.5 8 8"/></svg>',
    );
    registerWidgetAction({
        id: 'desktop-pop-out',
        target: 'context:body',
        label: 'Pop out into a new window',
        icon: 'desktop-pop-out',
        run: () => {
            const ws = active();
            const key = ws && tabKeys.get(ws);
            if (ws && key) popOut(ws, key);
        },
    });
}
