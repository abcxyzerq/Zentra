import { createButton } from '@luxalgo/vela-ui/button';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { injectStyles } from '../../src/ui';
import type { SidePanelHeader } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { el } from '../lib/dom';
import type { TradeFeed } from '../trading/trade-feed';
import { createCalendarPage } from './calendar';
import { accountKey, accountTrades, journalStats, type DayNote, type JournalTrade, type TradeNote } from './model';
import { createOverview } from './overview';
import { createReportsPage } from './reports';
import type { JournalStore } from './store';
import { createTradesPage } from './trades';
import { STYLE, type JournalCtx, type JournalPage } from './ui';

export interface JournalViewOptions {
    store: JournalStore;
    live: TradeFeed;
    header: SidePanelHeader;
    /** The chart of the workspace the panel belongs to. */
    chart(): Vela | undefined;
}

type Tab = 'overview' | 'trades' | 'calendar' | 'reports';

/** True when a note holds nothing worth keeping. */
const blank = (note: object): boolean => !Object.values(note).some((v) => v !== undefined && v !== '' && v !== false && !(Array.isArray(v) && !v.length));

/** The journal in a panel body: an account's trades, their figures, a calendar, reports and notes. */
export function mountJournalView(body: HTMLElement, opts: JournalViewOptions): { open(): void; destroy(): void } {
    injectStyles('zentra-journal-style', STYLE);
    const { store, live, header } = opts;
    const offs: Array<() => void> = [];
    let account = '';
    let trades: JournalTrade[] = [];
    let tab: Tab = 'overview';

    // ---- the account it follows, its sync, the panel's own controls ----
    const who = el('span', 'zj-who');
    const status = el('span', 'zj-status');
    const syncButton = createButton({ text: 'Sync', variant: 'ghost', size: 'xs', onClick: () => void sync() });
    const maximize = createButton({ icon: 'maximize', label: 'Cover the charts', variant: 'ghost', size: 'icon-sm', onClick: () => setMaximized(true) });
    const restore = createButton({ icon: 'restore', label: 'Dock beside the charts', variant: 'ghost', size: 'icon-sm', onClick: () => setMaximized(false) });
    const closeButton = createButton({ icon: 'close', label: 'Close', variant: 'ghost', size: 'icon-sm', onClick: () => header.close() });
    const setMaximized = (on: boolean): void => {
        header.setMaximized(on);
        maximize.el.hidden = header.maximized;
        restore.el.hidden = !header.maximized;
    };

    // ---- what the pages read ----
    const root = el('div', 'zj');
    const ctx: JournalCtx = {
        store,
        root,
        account: () => account,
        currency: () => store.data.accounts[account]?.currency ?? '',
        trades: () => trades,
        openTrade(key, review) {
            show('trades');
            tradesPage.select(key, review);
        },
        showOnChart(t) {
            const chart = opts.chart();
            if (!chart) return;
            const pad = Math.max((t.closedAt - t.openedAt) * 1.5, 30 * 60_000);
            setMaximized(false);
            void chart.setMarket({ symbol: t.symbol, visibleRange: { from: t.openedAt - pad, to: t.closedAt + pad } });
        },
        updateTrade(key, change: (n: TradeNote) => void) {
            store.update((d) => {
                const n = (d.trades[key] ??= {});
                change(n);
                if (blank(n)) delete d.trades[key];
            });
        },
        updateDay(day, change: (n: DayNote) => void) {
            store.update((d) => {
                const n = (d.days[day] ??= {});
                change(n);
                if (blank(n)) delete d.days[day];
            });
        },
    };

    // ---- pages ----
    const tradesPage = createTradesPage(ctx);
    const pages: Record<Tab, JournalPage> = {
        overview: createOverview(ctx, (t) => show(t)),
        trades: tradesPage,
        calendar: createCalendarPage(ctx),
        reports: createReportsPage(ctx),
    };
    const tabs = createTabs({
        items: [
            { value: 'overview', label: 'Overview' },
            { value: 'trades', label: 'Trades' },
            { value: 'calendar', label: 'Calendar' },
            { value: 'reports', label: 'Reports' },
        ],
        defaultValue: 'overview',
        onValueChange: (v) => show(v as Tab),
    });
    for (const [value, page] of Object.entries(pages)) tabs.panel(value, page.el);
    root.append(
        el('div', 'zj-top', el('div', 'zj-brand', 'Zentra ', el('em', '', 'Journal')), tabs.el, el('span', 'zj-grow'), el('div', 'zj-sync', who, status, syncButton.el), maximize.el, restore.el, closeButton.el),
        ...Object.values(pages).map((p) => p.el),
    );
    body.append(root);

    // Only the page in front draws; the others draw when they come to the front.
    const dirty = new Set<Tab>();
    const show = (next: Tab): void => {
        tab = next;
        tabs.setValue(next);
        for (const [value, page] of Object.entries(pages)) page.el.hidden = value !== next;
        if (dirty.delete(next)) pages[next].render();
    };

    // ---- data flow ----
    /** The account logged in to the terminal; while none is, the one synced last. */
    const followed = (): string => {
        const a = live.snapshot?.account;
        const connected = a ? accountKey(a.login, a.server) : '';
        if (connected in store.data.accounts) return connected;
        const saved = Object.entries(store.data.accounts).sort(([, x], [, y]) => (y.syncedAt ?? 0) - (x.syncedAt ?? 0));
        return saved[0]?.[0] ?? '';
    };
    const render = (): void => {
        const next = followed();
        if (next !== account) {
            account = next;
            tradesPage.select(null);
        }
        trades = accountTrades(store.data, account);
        const a = store.data.accounts[account];
        who.textContent = a ? `${a.alias ? `${a.alias} · ` : ''}${a.login} · ${a.server}` : '';
        tabs.setCount('trades', journalStats(trades).toReview || null);
        for (const value of Object.keys(pages) as Tab[]) dirty.add(value);
        dirty.delete(tab);
        pages[tab].render();
    };
    offs.push(store.on(render));

    const sync = async (): Promise<void> => {
        const a = live.snapshot?.account;
        if (!a) {
            status.textContent = 'MetaTrader 5 is not connected; showing saved trades.';
            return;
        }
        syncButton.setDisabled(true);
        status.textContent = 'Syncing…';
        try {
            const added = await store.sync(a);
            render();
            status.textContent = `Synced ${new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })}${added ? ` · ${added} new deal${added === 1 ? '' : 's'}` : ''}`;
        } catch (error) {
            status.textContent = error instanceof Error ? error.message : String(error);
        } finally {
            syncButton.setDisabled(false);
        }
    };

    // A position that closes or opens writes deals: read them once they settle.
    let positions = '';
    let login = '';
    let timer: ReturnType<typeof setTimeout> | undefined;
    let opened = false;
    offs.push(
        live.on((snap) => {
            const now = snap ? snap.positions.map((p) => p.ticket).join() : positions;
            const who = snap ? accountKey(snap.account.login, snap.account.server) : login;
            if (opened && (now !== positions || who !== login)) {
                clearTimeout(timer);
                timer = setTimeout(() => void sync(), 1_500);
            }
            positions = now;
            login = who;
        }),
    );

    show('overview');
    void store.ready.then(render);
    return {
        open() {
            setMaximized(true);
            opened = true;
            void store.ready.then(sync);
        },
        destroy() {
            clearTimeout(timer);
            for (const off of offs) off();
            for (const page of Object.values(pages)) page.destroy();
            tabs.destroy();
            root.remove();
        },
    };
}
