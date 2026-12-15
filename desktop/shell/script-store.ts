import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';

/** A script the user saved in the Script panel. */
export interface SavedScript {
    id: string;
    name: string;
    source: string;
    favorite?: boolean;
    /** When it was last saved. */
    updatedAt?: number;
    /** Set while an agent wrote the saved text; absent means the user did. */
    author?: 'agent';
    /** The agent session that created it; absent on scripts saved before agents had sessions. */
    owner?: string;
}

const STORE_KEY = 'zentra.scripts';
/** Editor text not saved yet, per script id, so a closed window never loses an edit. */
const DRAFT_KEY = 'zentra.scripts.drafts';

/** The id a script's indicator carries on a chart, so the panel and the picker find it again. */
export const scriptIndicatorId = (id: string): string => `script:${id}`;

/** shortcut: a comment or string holding `strategy(` reads as a strategy; parse the script if that bites. */
export const isStrategy = (source: string): boolean => /\bstrategy\s*\(/.test(source);

function loadScripts(): SavedScript[] {
    const saved = readJson(STORE_KEY);
    if (!Array.isArray(saved)) return [];
    return saved.filter((s): s is SavedScript => !!s && typeof s === 'object' && typeof (s as SavedScript).id === 'string' && typeof (s as SavedScript).source === 'string');
}

function loadDrafts(): Record<string, string> {
    const saved = readJson(DRAFT_KEY);
    if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return {};
    return Object.fromEntries(Object.entries(saved).filter((e): e is [string, string] => typeof e[1] === 'string'));
}

export type ScriptStore = ReturnType<typeof createScriptStore>;

/**
 * The saved scripts the Script panel edits, the Indicators dialog lists and the Backtest panel
 * runs. Requests to open a script in the editor or in the backtest wait here until a panel takes
 * them, since a panel mounts only when it first opens.
 */
export function createScriptStore() {
    let scripts = loadScripts();
    let drafts = loadDrafts();
    const changed = createEmitter();
    const opened = createEmitter<[string | null]>();
    const backtested = createEmitter<[string]>();
    let pendingOpen: { id: string | null } | undefined;
    let pendingBacktest: { id: string } | undefined;

    const persist = () => {
        writeJson(STORE_KEY, scripts);
        changed.emit();
    };
    // Another window (a pop-out) saved: read its scripts.
    globalThis.addEventListener?.('storage', (e: StorageEvent) => {
        if (e.key !== STORE_KEY && e.key !== DRAFT_KEY) return;
        scripts = loadScripts();
        drafts = loadDrafts();
        changed.emit();
    });

    return {
        /** Favorites first, then by name. */
        list(): SavedScript[] {
            return [...scripts].sort((a, b) => Number(!!b.favorite) - Number(!!a.favorite) || a.name.localeCompare(b.name));
        },
        get(id: string): SavedScript | undefined {
            return scripts.find((s) => s.id === id);
        },
        /** Add or replace a script; its draft is gone, since the saved text is now the editor's. A user save clears the agent mark and owner. */
        save(script: SavedScript, by: 'user' | 'agent' = 'user', owner?: string): void {
            const { author: _author, owner: _owner, ...rest } = script;
            const mark = by === 'agent' ? { author: 'agent' as const, ...(owner ? { owner } : {}) } : {};
            const next: SavedScript = { ...rest, ...mark, updatedAt: Date.now() };
            const i = scripts.findIndex((s) => s.id === script.id);
            scripts = i < 0 ? [...scripts, next] : scripts.map((s, n) => (n === i ? next : s));
            this.setDraft(script.id, undefined);
            persist();
        },
        remove(id: string): void {
            scripts = scripts.filter((s) => s.id !== id);
            this.setDraft(id, undefined);
            persist();
        },
        setFavorite(id: string, on: boolean): void {
            scripts = scripts.map((s) => (s.id === id ? { ...s, favorite: on || undefined } : s));
            persist();
        },
        /** A new name only: the saved code and any draft stay as they are. */
        rename(id: string, name: string): void {
            scripts = scripts.map((s) => (s.id === id ? { ...s, name } : s));
            persist();
        },
        draft(id: string): string | undefined {
            return drafts[id];
        },
        /** Keep (or, with undefined, drop) unsaved editor text. Listeners are not told: nothing listed changes. */
        setDraft(id: string, source: string | undefined): void {
            if (source === undefined) delete drafts[id];
            else drafts[id] = source;
            writeJson(DRAFT_KEY, drafts);
        },
        on: changed.on,
        /** Ask the Script panel to show a script, or a new one with null. */
        open(id: string | null): void {
            pendingOpen = { id };
            opened.emit(id);
        },
        onOpen: opened.on,
        takeOpen(): { id: string | null } | undefined {
            const req = pendingOpen;
            pendingOpen = undefined;
            return req;
        },
        /** Ask the Backtest panel to select a strategy. */
        openBacktest(id: string): void {
            pendingBacktest = { id };
            backtested.emit(id);
        },
        onBacktest: backtested.on,
        takeBacktest(): { id: string } | undefined {
            const req = pendingBacktest;
            pendingBacktest = undefined;
            return req;
        },
    };
}

/** The app's one store: every window reads the same webview storage. */
export const scriptStore = createScriptStore();
