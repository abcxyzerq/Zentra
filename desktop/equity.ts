import type { TradeRouter } from './trade-route';

const money = (v: number): string => v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/**
 * The equity of the account `root`'s tab trades on, in its bottom bar left of the chart
 * settings button: the terminal's account, or the replay's demo account while the tab replays.
 */
export function installEquity(root: HTMLElement, router: TradeRouter): void {
    // shortcut: the bottom bar has no slot for host content, so the readout is placed next to its gear; add a slot if another host needs one.
    const gear = root.querySelector<HTMLElement>(':scope > .vela-widget-bottombar > .vela-bb-settings');
    if (!gear) return;
    const el = document.createElement('span');
    el.style.cssText = 'margin-inline-start:6px;font-weight:600;font-variant-numeric:tabular-nums;white-space:nowrap;';
    gear.before(el);
    const feed = router.routed(root);
    const render = (): void => {
        const a = feed.snapshot?.account;
        el.hidden = !a;
        el.textContent = a ? `Equity ${money(a.equity)} ${a.currency}` : '';
        el.title = a ? `Balance ${money(a.balance)} ${a.currency}` : '';
    };
    const off = feed.on(() => {
        if (!el.isConnected) return off();
        render();
    });
    render();
}
