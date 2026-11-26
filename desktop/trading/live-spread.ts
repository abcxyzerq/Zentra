import { registerWidgetAttachment } from '../../src/plugin';
import type { VelaWorkspace } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import { chartSymbol } from './trade-feed';
import type { TradeRouter } from './trade-route';

/** Each workspace's teardown, run when the workspace goes (a tab closes). */
const teardowns = new Map<Element, () => void>();
registerWidgetAttachment({ id: 'desktop.live-spread', mount: (ctx) => () => teardowns.get(ctx.host)?.() });

/**
 * Bid and ask lines that follow the market: every chart of `workspace` gets its symbol's live
 * spread (ask − bid) from the account its tab trades on — the terminal's quotes, or the replay's
 * while the tab replays. A symbol's looked-up spread is the one it had at that moment, and none
 * at all from a terminal running an Expert Advisor that predates it.
 */
export function registerLiveSpread(workspace: VelaWorkspace, router: TradeRouter): void {
    const cells = new Map<string, () => void>();
    const bind = (id: string, chart: Vela): void => {
        if (cells.has(id)) return;
        let symbol = '';
        let unwatch: () => void = () => {};
        let last: number | null = null;
        const push = (): void => {
            const spec = symbol ? router.feedFor(workspace.root).specOf(symbol) : undefined;
            const spread = spec && spec.bid > 0 && spec.ask >= spec.bid ? Number((spec.ask - spec.bid).toFixed(spec.digits)) : null;
            if (spread === last) return;
            last = spread;
            chart.renderer.setSpread(spread);
        };
        const follow = (): void => {
            unwatch();
            symbol = chartSymbol(chart);
            unwatch = symbol ? router.live.watch(symbol) : () => {};
            last = null; // the new symbol's looked-up spread replaced ours: push again
            push();
        };
        const offs = [chart.on('market:changed', follow), router.on(push)];
        follow();
        cells.set(id, () => {
            unwatch();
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
