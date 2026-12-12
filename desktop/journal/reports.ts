import { createDataTable, type DataTableColumn } from '@luxalgo/vela-ui/data-table';
import { el } from '../lib/dom';
import { breakdown, type BreakdownRow, type Dimension } from './model';
import { card, label, pct, signed, tone, type JournalCtx, type JournalPage } from './ui';

const SECTIONS: Array<[Dimension, string, string]> = [
    ['symbol', 'By symbol', 'Symbol'],
    ['direction', 'Long vs short', 'Side'],
    ['weekday', 'By weekday', 'Day'],
    ['hour', 'By hour opened', 'Hour'],
    ['hold', 'By holding time', 'Held'],
    ['setup', 'By setup', 'Setup'],
    ['tag', 'By tag', 'Tag'],
    ['mistake', 'By mistake', 'Mistake'],
];

/** Reports: the account's trades grouped by symbol, side, time, setup, tag and mistake. */
export function createReportsPage(ctx: JournalCtx): JournalPage {
    const sections = SECTIONS.map(([by, title, head]) => {
        const columns: DataTableColumn<BreakdownRow>[] = [
            { id: 'key', header: head, cell: (r) => r.key, sort: (r) => r.key },
            { id: 'trades', header: 'Trades', align: 'end', cell: (r) => r.trades, sort: (r) => r.trades },
            { id: 'win', header: 'Win %', align: 'end', cell: (r) => pct(r.wins / r.trades), sort: (r) => r.wins / r.trades },
            { id: 'net', header: 'Net P&L', align: 'end', cell: (r) => signed(r.net), sort: (r) => r.net, tone: (r) => tone(r.net) },
            { id: 'avg', header: 'Per trade', align: 'end', cell: (r) => signed(r.net / r.trades), sort: (r) => r.net / r.trades, tone: (r) => tone(r.net) },
        ];
        const table = createDataTable<BreakdownRow>({ columns, rowKey: (r) => r.key, empty: () => el('div', 'zj-hint', `No ${head.toLowerCase()} on these trades yet. Add one when you review a trade.`) });
        return { by, table, el: card('', label(title), table.el) };
    });
    const empty = el('div', 'zj-empty', el('h2', '', 'Nothing to report yet'), "Reports group the account's closed trades.");
    const page = el('div', 'zj-page', empty, el('div', 'zj-reports', ...sections.map((s) => s.el)));

    return {
        el: page,
        render() {
            const trades = ctx.trades();
            empty.hidden = trades.length > 0;
            (page.lastElementChild as HTMLElement).hidden = !trades.length;
            for (const s of sections) s.table.setRows(breakdown(trades, s.by));
        },
        destroy() {
            for (const s of sections) s.table.destroy();
        },
    };
}
