import { registerIcon, registerSidePanel } from '../../src/plugin';
import type { Mt5Provider } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import type { TradeFeed } from '../trading/trade-feed';
import { createJournalStore, type JournalStore } from '../journal/store';
import { mountJournalView } from '../journal/view';

/**
 * Zentra Journal in the right rail: its button opens the journal over the charts. Every tab's
 * panel shows the same journal; it reads the account's closed deals from the terminal when it
 * opens and whenever a position opens or closes while it is open. Returns the journal, which the
 * Telegram bot's cards read too.
 */
export function registerJournalPanel(mt5: Pick<Mt5Provider, 'call'>, live: TradeFeed): JournalStore {
    registerIcon(
        'desktop-journal',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 2.5h7a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-7z"/><path d="M5.5 2.5v11M7.5 5.5h2M7.5 7.5h2"/><path d="M13.5 4.5v6"/></svg>',
    );
    const store = createJournalStore(mt5);
    registerSidePanel({
        id: 'desktop.journal',
        title: 'Journal',
        icon: 'desktop-journal',
        placement: 'column',
        maximizable: true,
        // The journal draws its own top bar, with the dock and close buttons.
        header: 'none',
        width: 960,
        resizable: true,
        minWidth: 420,
        mount(_ctx, body, header) {
            let chart: Vela | undefined;
            const view = mountJournalView(body, { store, live, header, chart: () => chart });
            return {
                onChart(next) {
                    chart = next;
                },
                onOpen: view.open,
                destroy: view.destroy,
            };
        },
    });
    return store;
}
