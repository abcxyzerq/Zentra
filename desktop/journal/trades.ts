import { createButton } from '@luxalgo/vela-ui/button';
import { createDataTable, type DataTableColumn } from '@luxalgo/vela-ui/data-table';
import { createInput } from '@luxalgo/vela-ui/input';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createSelect } from '@luxalgo/vela-ui/select';
import { createTextArea } from '@luxalgo/vela-ui/text-area';
import { attrs, el } from '../lib/dom';
import type { JournalTrade, TradeNote } from './model';
import { card, duration, label, price, rr, shotsEditor, sideLabel, signed, tone, toneClass, when, type JournalCtx, type JournalPage } from './ui';

/** A comma-separated list as a clean list, or undefined when empty. */
const list = (text: string): string[] | undefined => {
    const out = [...new Set(text.split(',').map((s) => s.trim()).filter(Boolean))];
    return out.length ? out : undefined;
};

/** The trades: a filtered table and the trade under review beside it. */
export function createTradesPage(ctx: JournalCtx): JournalPage & { select(key: string | null, review?: boolean): void } {
    let selected: string | null = null;
    let shown: JournalTrade[] = [];
    let side = 'all';
    let result = 'all';
    let review = 'all';
    let query = '';

    const search = createInput({ type: 'search', size: 'sm', placeholder: 'Search symbol, tag, setup, note' });
    search.input.addEventListener('input', () => {
        query = search.input.value.trim().toLowerCase();
        render();
    });
    const filter = (options: Array<[string, string]>, set: (v: string) => void) =>
        createSelect({ options: options.map(([value, text]) => ({ value, label: text })), value: 'all', size: 'sm', onValueChange: (v) => (set(v), render()) });
    const sideFilter = filter([['all', 'Long & short'], ['long', 'Long'], ['short', 'Short']], (v) => (side = v));
    const resultFilter = filter([['all', 'Wins & losses'], ['win', 'Wins'], ['loss', 'Losses']], (v) => (result = v));
    const reviewFilter = filter([['all', 'Any review'], ['todo', 'To review'], ['done', 'Reviewed']], (v) => (review = v));
    const count = el('span', 'zj-count');

    const columns: DataTableColumn<JournalTrade>[] = [
        { id: 'closed', header: 'Closed', cell: (t) => when(t.closedAt), sort: (t) => t.closedAt },
        { id: 'symbol', header: 'Symbol', cell: (t) => t.symbol, sort: (t) => t.symbol },
        { id: 'side', header: 'Side', cell: sideLabel, sort: (t) => t.direction },
        { id: 'lots', header: 'Lots', align: 'end', cell: (t) => price(t.volume), sort: (t) => t.volume },
        { id: 'net', header: 'Net', align: 'end', cell: (t) => signed(t.net), sort: (t) => t.net, tone: (t) => tone(t.net) },
        { id: 'r', header: 'R', align: 'end', cell: (t) => rr(t.r, false), sort: (t) => t.r ?? 0 },
        { id: 'rating', header: 'Rating', cell: (t) => (t.note.rating ? '★'.repeat(t.note.rating) : ''), sort: (t) => t.note.rating ?? 0 },
        { id: 'setup', header: 'Setup', cell: (t) => t.note.setup ?? '', sort: (t) => t.note.setup ?? '' },
        { id: 'tags', header: 'Tags', cell: (t) => [...(t.note.tags ?? []), ...(t.note.mistakes ?? [])].join(', ') },
        { id: 'reviewed', header: '', title: 'Reviewed', align: 'center', width: '28px', cell: (t) => (t.note.reviewed ? '✓' : ''), sort: (t) => (t.note.reviewed ? 1 : 0), tone: () => 'muted' },
    ];
    const table = createDataTable<JournalTrade>({ columns, rowKey: (t) => t.key, sort: { column: 'closed', dir: 'desc' }, onRowClick: (t) => select(t.key), empty: () => el('div', 'zj-empty', 'No trades match.') });
    const detail = card('zj-detail');
    detail.hidden = true;
    const page = el(
        'div',
        'zj-page',
        el('div', 'zj-toolbar', search.el, sideFilter.el, resultFilter.el, reviewFilter.el, count),
        el('div', 'zj-split', card('zj-table', table.el), detail),
    );

    /** Marks the chosen trade's row by the key each row carries; the table redraws its rows on a sort. */
    const mark = (): void => {
        for (const row of table.el.querySelectorAll<HTMLElement>('[data-slot=data-table-row]')) row.toggleAttribute('data-selected', row.dataset.key === selected);
    };
    table.el.addEventListener('click', mark);

    const matches = (t: JournalTrade): boolean => {
        if (side !== 'all' && t.direction !== side) return false;
        if (result === 'win' ? t.net <= 0 : result === 'loss' ? t.net >= 0 : false) return false;
        if (review === 'todo' ? t.note.reviewed : review === 'done' ? !t.note.reviewed : false) return false;
        if (!query) return true;
        const n = t.note;
        return [t.symbol, n.setup, n.notes, ...(n.tags ?? []), ...(n.mistakes ?? [])].some((s) => s?.toLowerCase().includes(query));
    };

    function select(key: string | null, onlyToReview?: boolean): void {
        if (onlyToReview) {
            review = 'todo';
            reviewFilter.setValue('todo');
            render();
            key = shown[0]?.key ?? null;
        }
        selected = key;
        mark();
        renderDetail();
    }

    const renderDetail = (): void => {
        const t = shown.find((x) => x.key === selected) ?? ctx.trades().find((x) => x.key === selected);
        detail.hidden = !t;
        if (!t) return detail.replaceChildren();
        const note = (change: (n: TradeNote) => void): void => ctx.updateTrade(t.key, change);
        const fact = (name: string, value: string): Node[] => [el('dt', '', name), el('dd', '', value)];
        const at = shown.findIndex((x) => x.key === t.key);
        const step = (by: number, icon: string, name: string) =>
            createButton({ icon, label: name, variant: 'ghost', size: 'icon-sm', disabled: at < 0 || !shown[at + by], onClick: () => select(shown[at + by]!.key) });
        const close = createButton({ icon: 'close', label: 'Close', variant: 'ghost', size: 'icon-sm', onClick: () => select(null) });

        const stars = el('div', 'zj-stars');
        const paintStars = (value: number): void =>
            stars.replaceChildren(
                ...[1, 2, 3, 4, 5].map((v) => {
                    const b = attrs(el('button', { type: 'button', textContent: '★' }), { 'aria-label': `${v} of 5`, 'aria-pressed': String(v <= value) });
                    b.addEventListener('click', () => {
                        const next = v === value ? 0 : v;
                        note((n) => (n.rating = next || undefined));
                        paintStars(next);
                    });
                    return b;
                }),
            );
        paintStars(t.note.rating ?? 0);
        const reviewed = createButton({
            text: t.note.reviewed ? 'Reviewed ✓' : 'Mark reviewed',
            variant: t.note.reviewed ? 'secondary' : 'default',
            size: 'sm',
            onClick: () => {
                const done = !t.note.reviewed;
                note((n) => (n.reviewed = done || undefined));
                // Reviewing from the review queue moves on to the next trade still to review.
                if (done && review === 'todo') select(shown.find((x) => x.key !== t.key)?.key ?? null);
            },
        });

        const level = (name: string, key: 'sl' | 'tp', value: number | null): HTMLElement => {
            // An empty field reads 0: no level.
            const input = createNumberInput({ value: value ?? 0, min: 0, emptyValue: 0, steppers: false, onChange: (v) => note((n) => (n[key] = v > 0 ? v : undefined)) });
            return el('label', 'zj-field', name, input.el);
        };
        const text = (name: string, value: string, placeholder: string, set: (n: TradeNote, v: string) => void): HTMLElement =>
            el('label', 'zj-field', name, createInput({ size: 'sm', fill: true, value, placeholder, onChange: (v) => note((n) => set(n, v)) }).el);
        const notes = createTextArea({ value: t.note.notes ?? '', rows: 4, autoGrow: true, maxLines: 16, placeholder: 'Why you took it, how you managed it, what to repeat.', onChange: (v) => note((n) => (n.notes = v || undefined)) });
        const showOnChart = createButton({ text: 'Show on chart', variant: 'outline', size: 'sm', onClick: () => ctx.showOnChart(t) });
        const execs = el(
            'div',
            'zj-execs',
            ...t.deals.flatMap((d) => [
                el('span', 'zj-sub', when(d.time)),
                el('span', '', `${d.type === 'buy' ? 'Buy' : 'Sell'} ${d.entry}`),
                el('span', '', `${price(d.volume)} @ ${price(d.price)}`),
                el('span', toneClass(d.profit + d.commission + d.swap + d.fee), signed(d.profit + d.commission + d.swap + d.fee)),
            ]),
        );

        detail.replaceChildren(
            el('div', 'zj-title', el('strong', '', t.symbol), el('span', 'zj-tag', sideLabel(t)), el('span', 'zj-sub', `${price(t.volume)} lots`), el('b', toneClass(t.net), signed(t.net))),
            el('div', 'zj-toolbar', step(-1, 'chevron-left', 'Newer trade').el, step(1, 'chevron-right', 'Older trade').el, el('span', 'zj-sub', at < 0 ? '' : `${at + 1} of ${shown.length}`), el('span', 'zj-count', ''), close.el),
            el('dl', 'zj-facts', ...fact('Opened', when(t.openedAt)), ...fact('Closed', when(t.closedAt)), ...fact('Entry', price(t.entry)), ...fact('Exit', price(t.exit)), ...fact('Held', duration(t.closedAt - t.openedAt)), ...fact('R', rr(t.r))),
            el('div', 'zj-toolbar', stars, el('span', 'zj-count', ''), reviewed.el),
            el('div', 'zj-pair', level('Stop loss', 'sl', t.sl), level('Take profit', 'tp', t.tp)),
            text('Setup', t.note.setup ?? '', 'Breaker, FVG retest, …', (n, v) => (n.setup = v.trim() || undefined)),
            text('Tags, comma separated', (t.note.tags ?? []).join(', '), 'A+, London, news', (n, v) => (n.tags = list(v))),
            text('Mistakes, comma separated', (t.note.mistakes ?? []).join(', '), 'Moved stop, early exit', (n, v) => (n.mistakes = list(v))),
            el('label', 'zj-field', 'Notes', notes.el),
            el('div', 'zj-field', 'Pictures', shotsEditor(ctx, () => ctx.store.data.trades[t.key]?.shots, (shots) => note((n) => (n.shots = shots.length ? shots : undefined)))),
            label('Executions'),
            execs,
            showOnChart.el,
        );
    };

    /** The detail pane holds what is being typed: rebuild it only when its trade's facts changed. */
    let shownDetail = '';
    function render(): void {
        shown = ctx.trades().filter(matches);
        table.setRows(shown);
        count.textContent = `${shown.length} trade${shown.length === 1 ? '' : 's'}`;
        mark();
        const t = ctx.trades().find((x) => x.key === selected);
        if (selected && !t) return select(null);
        const facts = t ? `${t.key}|${t.net}|${t.sl}|${t.tp}|${t.note.reviewed}|${shown.indexOf(t)}|${shown.length}` : '';
        if (facts !== shownDetail) {
            shownDetail = facts;
            renderDetail();
        }
    }

    return {
        el: page,
        render,
        select,
        destroy() {
            table.destroy();
        },
    };
}
