import { registerWidgetAttachment } from '../../src/plugin';
import type { VelaWorkspace, WorkspaceStorage } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import { chartSymbol } from '../trading/trade-feed';
import { loadPresetStorage } from './preset';

type Drawing = ReturnType<Vela['drawings']['toJSON']>['drawings'][number];

/** A symbol's drawings, and the fingerprint of every drawing it ever held, as each edit left
 *  it: a tab saved before a drawing was removed or changed elsewhere must not bring the old
 *  one back. */
export interface SymbolDrawings {
    drawings: Drawing[];
    seen: string[];
}

/** How many fingerprints a symbol keeps: the oldest go first. */
const SEEN_MAX = 2000;

/** A short hash of a drawing's whole content. */
export function fingerprint(d: Drawing): string {
    const text = JSON.stringify(d);
    let h = 2166136261;
    for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
    return (h >>> 0).toString(36);
}

/** `seen` with the fingerprints of `drawings` added, capped. */
export function remember(seen: readonly string[], drawings: readonly Drawing[]): string[] {
    const out = new Set(seen);
    for (const d of drawings) out.add(fingerprint(d));
    const list = [...out];
    return list.length > SEEN_MAX ? list.slice(list.length - SEEN_MAX) : list;
}

/** The stored file of a symbol, or null when it has none or it cannot be read. */
export function readSymbolDrawings(raw: string | null): SymbolDrawings | null {
    try {
        const v = raw ? (JSON.parse(raw) as Partial<SymbolDrawings>) : null;
        if (!v || !Array.isArray(v.drawings)) return null;
        const drawings = v.drawings.filter((d): d is Drawing => !!d && typeof (d as { id?: unknown }).id === 'string');
        const seen = Array.isArray(v.seen) ? v.seen.filter((id): id is string => typeof id === 'string') : [];
        return { drawings, seen: remember(seen, drawings) };
    } catch {
        return null;
    }
}

/**
 * `file` with the drawings of `own` it never held, as they are: a chart's drawings join its
 * symbol's. Ids are only unique within one chart, so a joining drawing whose id is taken gets
 * the next free `dw-N`.
 */
export function mergeSymbolDrawings(file: SymbolDrawings | null, own: readonly Drawing[]): SymbolDrawings {
    if (!file) return { drawings: [...own], seen: remember([], own) };
    const seen = new Set(file.seen);
    const extra = own.filter((d) => !seen.has(fingerprint(d)));
    if (!extra.length) return file;
    const ids = new Set(file.drawings.map((d) => d.id));
    let next = Math.max(0, ...[...ids].map((id) => Number(/^dw-(\d+)$/.exec(id)?.[1] ?? 0)), ...extra.map((d) => Number(/^dw-(\d+)$/.exec(d.id)?.[1] ?? 0)));
    const joined = extra.map((d) => {
        if (!ids.has(d.id)) {
            ids.add(d.id);
            return d;
        }
        const id = `dw-${++next}`;
        ids.add(id);
        return { ...d, id };
    });
    const drawings = [...file.drawings, ...joined];
    return { drawings, seen: remember(file.seen, [...extra, ...joined]) };
}

/** The file a symbol's drawings live in: one per symbol, so two windows editing different
 *  symbols never write over each other. Every character outside the file-name set is escaped. */
export function symbolFileKey(symbol: string): string {
    const safe = encodeURIComponent(symbol)
        .replace(/[!'()*~_]/g, (ch) => `%${ch.charCodeAt(0).toString(16).toUpperCase()}`)
        .replace(/%/g, '_');
    return `vela-desktop-drawings-${safe}`;
}

/** One open symbol in this window: its drawings and the charts showing it. */
interface Entry {
    file: SymbolDrawings;
    storage: WorkspaceStorage;
    key: string;
    charts: Set<(drawings: Drawing[]) => void>;
    timer?: ReturnType<typeof setTimeout>;
}
const open = new Map<string, Promise<Entry>>();

function entryOf(symbol: string): Promise<Entry> {
    let p = open.get(symbol);
    if (!p) {
        const key = symbolFileKey(symbol);
        p = loadPresetStorage(key).then(async (storage) => {
            const file = readSymbolDrawings(await storage.get(key)) ?? { drawings: [], seen: [] };
            return { file, storage, key, charts: new Set() };
        });
        open.set(symbol, p);
    }
    return p;
}

function save(e: Entry): void {
    clearTimeout(e.timer);
    e.timer = setTimeout(() => void e.storage.set(e.key, JSON.stringify(e.file)), 300);
}

/** Each workspace's teardown, run when the workspace goes (a tab closes). */
const teardowns = new Map<Element, () => void>();
registerWidgetAttachment({ id: 'desktop.symbol-drawings', mount: (ctx) => () => teardowns.get(ctx.host)?.() });

/**
 * Drawings belong to their symbol, always: a chart shows the drawings of the symbol it is on,
 * whatever its tab or timeframe, and every chart on that symbol in this window follows an edit
 * at once. Closing a tab keeps them; the next chart that opens the symbol finds them.
 */
export function registerSymbolDrawings(workspace: VelaWorkspace): void {
    const cells = new Map<string, () => void>();
    const bind = (id: string, chart: Vela): void => {
        if (cells.has(id)) return;
        chart.drawings.setClearOnSymbolChange(true);
        let symbol = '';
        let entry: Entry | null = null;
        let first = true;
        let applying = false;
        let token = 0;
        const apply = (drawings: Drawing[]): void => {
            applying = true;
            try {
                chart.drawings.fromJSON({ version: 1, drawings });
            } finally {
                applying = false;
            }
        };
        const leave = (): void => {
            entry?.charts.delete(apply);
            entry = null;
        };
        const follow = async (): Promise<void> => {
            const next = chartSymbol(chart);
            if (!next || next === symbol) return; // a timeframe change keeps the drawings
            leave();
            symbol = next;
            const t = ++token;
            // The drawings a tab carried from before they belonged to symbols join the symbol's.
            const own = first ? chart.drawings.toJSON().drawings : [];
            first = false;
            const e = await entryOf(next);
            if (t !== token) return;
            entry = e;
            const merged = mergeSymbolDrawings(e.file, own);
            if (merged !== e.file) {
                e.file = merged;
                save(e);
            }
            e.charts.add(apply);
            apply(e.file.drawings);
        };
        const changed = (): void => {
            if (applying || !entry) return;
            const drawings = chart.drawings.toJSON().drawings;
            entry.file = { drawings, seen: remember(entry.file.seen, drawings) };
            save(entry);
            for (const peer of entry.charts) if (peer !== apply) peer(drawings);
        };
        const offs = [
            chart.on('market:changed', () => void follow()),
            chart.on('drawing:created', changed),
            chart.on('drawing:edited', changed),
            chart.on('drawing:removed', changed),
            chart.on('drawing:history', changed),
        ];
        void follow();
        cells.set(id, () => {
            token++;
            leave();
            for (const off of offs) off();
        });
    };
    const unbind = (id: string): void => {
        cells.get(id)?.();
        cells.delete(id);
    };
    for (const cell of workspace.cells()) bind(cell.id, cell.chart);
    const offCreated = workspace.on('cell:created', ({ id }) => {
        const cell = workspace.cell(id);
        if (cell) bind(id, cell.chart);
    });
    const offDestroyed = workspace.on('cell:destroyed', ({ id }) => unbind(id));
    teardowns.set(workspace.root, () => {
        offCreated();
        offDestroyed();
        for (const id of [...cells.keys()]) unbind(id);
        teardowns.delete(workspace.root);
    });
}
