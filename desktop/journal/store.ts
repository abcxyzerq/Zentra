import type { Mt5Account, Mt5Provider } from '../../src/data/providers/mt5';
import { loadDeals } from '../trading/closed-trades';
import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';
import { tauri } from '../lib/tauri';
import { accountKey, emptyJournal, fromLegacy, mergeDeals, type JournalData, type JournalDeal, type LegacyDump, type Shot } from './model';

// Where the journal keeps its data: in Zentra, a file in the app's data folder through the shell;
// in the browser preview of the desktop app, this browser's storage.

const DAY = 86_400_000;
/** A sync re-reads this much before the last one, for deals the terminal reports late. */
const OVERLAP_MS = 3 * DAY;
const SAVE_DELAY_MS = 300;
const PREVIEW_KEY = 'zentra-journal';
const PREVIEW_SHOT = 'zentra-journal-shot:';
const MIME: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif' };

type Invoke = <T>(command: string, args?: unknown, options?: { headers: Record<string, string> }) => Promise<T>;
const invoke = (): Invoke | undefined => tauri()?.core.invoke as Invoke | undefined;

export interface JournalStore {
    /** The journal as it stands; read it again after every change. */
    readonly data: JournalData;
    /** Settles once the saved journal (or the earlier journal's data) is read. */
    readonly ready: Promise<void>;
    on(cb: () => void): () => void;
    /** Change the journal in place; it saves a moment later. */
    update(change: (data: JournalData) => void): void;
    /** Read the logged-in account's new deals from the terminal; resolves to how many arrived. */
    sync(account: Mt5Account): Promise<number>;
    saveShot(file: Blob): Promise<Shot>;
    /** An address an `<img>` can show the picture from. */
    shotUrl(file: string): Promise<string>;
    removeShot(file: string): void;
}

async function readSaved(): Promise<JournalData> {
    const call = invoke();
    if (!call) return (readJson(PREVIEW_KEY) as JournalData | null) ?? emptyJournal();
    const text = await call<string | null>('journal_read');
    if (text) return JSON.parse(text) as JournalData;
    // The first start of this journal: carry the earlier journal over, once.
    const legacy = await call<string | null>('journal_legacy');
    const data = legacy ? fromLegacy(JSON.parse(legacy) as LegacyDump) : emptyJournal();
    await call('journal_write', { value: JSON.stringify(data) });
    return data;
}

export function createJournalStore(provider: Pick<Mt5Provider, 'call'>): JournalStore {
    const changes = createEmitter();
    let data = emptyJournal();
    let timer: ReturnType<typeof setTimeout> | undefined;
    let syncing: Promise<number> | null = null;
    const urls = new Map<string, string>();

    const save = (): void => {
        clearTimeout(timer);
        timer = undefined;
        const call = invoke();
        if (!call) return writeJson(PREVIEW_KEY, data);
        call('journal_write', { value: JSON.stringify(data) }).catch((error: unknown) => console.error('The journal could not be saved:', error));
    };
    // A change made just before the window closes is still written.
    addEventListener('pagehide', () => timer !== undefined && save());

    const ready = readSaved().then(
        (saved) => {
            data = saved;
            changes.emit();
        },
        (error: unknown) => console.error('The journal could not be read:', error),
    );

    const update = (change: (d: JournalData) => void): void => {
        change(data);
        changes.emit();
        clearTimeout(timer);
        timer = setTimeout(save, SAVE_DELAY_MS);
    };

    return {
        get data() {
            return data;
        },
        ready,
        on: changes.on,
        update,
        sync(account) {
            syncing ??= (async () => {
                await ready;
                const key = accountKey(account.login, account.server);
                const known = data.accounts[key];
                const startedAt = Date.now();
                const deals = (await loadDeals(provider, known?.syncedAt ? known.syncedAt - OVERLAP_MS : 0)) as unknown as JournalDeal[];
                const before = known?.deals.length ?? 0;
                update((d) => {
                    const a = (d.accounts[key] ??= { login: account.login, server: account.server, currency: account.currency, deals: [] });
                    a.currency = account.currency;
                    a.deals = mergeDeals(a.deals, deals);
                    a.syncedAt = startedAt;
                });
                return data.accounts[key]!.deals.length - before;
            })().finally(() => (syncing = null));
            return syncing;
        },
        async saveShot(file) {
            const ext = file.type.split('/')[1]?.replace('jpeg', 'jpg') ?? 'png';
            const name = file instanceof File ? file.name : `picture.${ext}`;
            const call = invoke();
            if (call) return { file: await call<string>('journal_shot_save', new Uint8Array(await file.arrayBuffer()), { headers: { 'x-ext': ext } }), name };
            const id = `${Date.now().toString(16)}.${ext}`;
            const url = await new Promise<string>((resolve, reject) => {
                const reader = new FileReader();
                reader.onload = () => resolve(String(reader.result));
                reader.onerror = () => reject(reader.error ?? new Error('The picture could not be read.'));
                reader.readAsDataURL(file);
            });
            writeJson(PREVIEW_SHOT + id, url);
            return { file: id, name };
        },
        async shotUrl(file) {
            const cached = urls.get(file);
            if (cached) return cached;
            const call = invoke();
            let url: string;
            if (call) {
                const bytes = await call<ArrayBuffer>('journal_shot_read', { name: file });
                url = URL.createObjectURL(new Blob([bytes], { type: MIME[file.split('.').pop() ?? ''] ?? 'image/png' }));
            } else {
                url = (readJson(PREVIEW_SHOT + file) as string | null) ?? '';
            }
            urls.set(file, url);
            return url;
        },
        removeShot(file) {
            const url = urls.get(file);
            if (url?.startsWith('blob:')) URL.revokeObjectURL(url);
            urls.delete(file);
            const call = invoke();
            if (call) call('journal_shot_remove', { name: file }).catch(() => {});
            else localStorage.removeItem(PREVIEW_SHOT + file);
        },
    };
}
