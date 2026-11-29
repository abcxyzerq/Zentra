import type { TradeRouter } from './trade-route';
import { money } from '../lib/format';


/**
 * The equity of the account `root`'s tab trades on, in its top bar left of the clock: the
 * terminal's account, or the replay's demo account while the tab replays.
 */
export function installEquity(root: HTMLElement, router: TradeRouter, onChange?: () => void): void {
    // shortcut: the top bar has no slot for host content, so the readout is placed next to its clock; add a slot if another host needs one.
    const clock = root.querySelector<HTMLElement>(':scope > .vela-widget-topbar .vela-bb-tz');
    if (!clock) return;
    const el = document.createElement('span');
    el.className = 'vd-equity';
    clock.before(el);
    const feed = router.routed(root);
    const render = (): void => {
        const a = feed.snapshot?.account;
        el.hidden = !a;
        el.textContent = a ? `Equity ${money(a.equity)} ${a.currency}` : '';
        el.title = a ? `Balance ${money(a.balance)} ${a.currency}` : '';
        onChange?.();
    };
    const off = feed.on(() => {
        if (!el.isConnected) return off();
        render();
    });
    render();
}
