import { createBarChart } from '@luxalgo/vela-ui/bar-chart';
import { createButton } from '@luxalgo/vela-ui/button';
import { createDataTable, type DataTableColumn } from '@luxalgo/vela-ui/data-table';
import { createInput } from '@luxalgo/vela-ui/input';
import { createLineChart } from '@luxalgo/vela-ui/line-chart';
import { createMonthGrid, type MonthGridDay } from '@luxalgo/vela-ui/month-grid';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createSelect } from '@luxalgo/vela-ui/select';
import { createStat, toneOf } from '@luxalgo/vela-ui/stat';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createTextArea } from '@luxalgo/vela-ui/text-area';
import { injectStyles } from '../../src/ui';
import type { SidePanelHeader } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { attrs, el } from '../lib/dom';
import { money } from '../lib/format';
import type { TradeFeed } from '../trading/trade-feed';
import { accountKey, accountTrades, dailySummary, dayKey, equityCurve, journalStats, ruleProgress, type JournalTrade, type PropRules, type Shot } from './model';
import type { JournalStore } from './store';

const STYLE = `
.vela-panel-body:has(> .zj) { padding:0; overflow:hidden; }
.zj { display:flex; flex-direction:column; height:100%; min-height:0; font:13px/1.45 var(--vela-font, sans-serif); color:var(--vela-fg); background:var(--vela-surface); }
.zj-head { display:flex; align-items:center; gap:8px; min-width:0; }
.zj-head [data-slot=select] { width:220px; }
.zj-status { color:var(--vela-fg-muted); font-size:12px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.zj-tabs { padding:8px 12px 0; }
.zj-page { flex:1; min-height:0; overflow:auto; padding:12px; }
.zj-page:where(:not([hidden])) { display:flex; flex-direction:column; gap:12px; }
.zj-stats { display:grid; grid-template-columns:repeat(auto-fill, minmax(130px, 1fr)); gap:8px; }
.zj-card { border:1px solid var(--vela-border); border-radius:var(--vela-radius-md, 6px); background:var(--vela-surface-elev); padding:10px 12px; display:flex; flex-direction:column; gap:8px; }
.zj-card h3 { margin:0; font-size:12px; font-weight:600; color:var(--vela-fg-muted); text-transform:uppercase; letter-spacing:.04em; display:flex; align-items:center; gap:8px; }
.zj-card h3 > span { flex:1; }
.zj-chart { height:200px; }
.zj-empty { color:var(--vela-fg-muted); padding:24px; text-align:center; }
.zj-rule { display:grid; grid-template-columns:110px 1fr 140px; align-items:center; gap:10px; font-size:12px; }
.zj-meter { height:6px; border-radius:3px; background:var(--vela-surface-sunken, var(--vela-border)); overflow:hidden; }
.zj-meter > i { display:block; height:100%; background:var(--vela-up); }
.zj-meter[data-tone=loss] > i { background:var(--vela-down); }
.zj-rule b { text-align:right; font-weight:500; color:var(--vela-fg-bright); }
.zj-form { display:grid; grid-template-columns:repeat(auto-fill, minmax(140px, 1fr)); gap:8px; align-items:end; }
.zj-form label { display:flex; flex-direction:column; gap:4px; font-size:12px; color:var(--vela-fg-muted); }
.zj-split { flex:1; min-height:0; display:flex; gap:12px; }
.zj-page:has(> .zj-split) { overflow:hidden; }
.zj-table { flex:1; min-width:0; min-height:0; }
.zj-detail { width:340px; flex:none; overflow:auto; }
.zj-detail:where(:not([hidden])) { display:flex; flex-direction:column; gap:12px; }
.zj-title { display:flex; align-items:baseline; gap:8px; font-size:15px; font-weight:600; color:var(--vela-fg-bright); }
.zj-title small { font-size:12px; font-weight:500; color:var(--vela-fg-muted); }
.zj-title b { margin-left:auto; }
.zj-facts { display:grid; grid-template-columns:auto 1fr auto 1fr; gap:4px 10px; font-size:12px; }
.zj-facts dt { color:var(--vela-fg-muted); }
.zj-facts dd { margin:0; color:var(--vela-fg-bright); }
.zj-pair { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
.zj-field { display:flex; flex-direction:column; gap:4px; font-size:12px; color:var(--vela-fg-muted); }
.zj-profit { color:var(--vela-up); }
.zj-loss { color:var(--vela-down); }
.zj-shots { display:flex; flex-wrap:wrap; gap:8px; outline:none; }
.zj-shots[data-drop] { outline:1px dashed var(--vela-accent); outline-offset:4px; }
.zj-shot { position:relative; width:96px; height:64px; border:1px solid var(--vela-border); border-radius:var(--vela-radius-sm, 4px); overflow:hidden; background:var(--vela-bg); cursor:zoom-in; padding:0; }
.zj-shot img { width:100%; height:100%; object-fit:cover; display:block; }
.zj-shot-x { position:absolute; top:2px; right:2px; width:18px; height:18px; border:0; border-radius:50%; background:rgba(0,0,0,.6); color:#fff; font-size:12px; line-height:18px; cursor:pointer; padding:0; }
.zj-hint { font-size:11.5px; color:var(--vela-fg-faint, var(--vela-fg-muted)); }
.zj-viewer { position:fixed; inset:0; z-index:1000; background:rgba(0,0,0,.8); display:flex; align-items:center; justify-content:center; cursor:zoom-out; }
.zj-viewer img { max-width:94vw; max-height:94vh; }
.zj-cal { display:flex; gap:12px; align-items:flex-start; }
.zj-cal > .zj-card:first-child { flex:1; min-width:0; }
.zj-cal > .zj-day { width:340px; flex:none; }
.zj-month { display:flex; align-items:center; gap:8px; }
.zj-month span { flex:1; text-align:center; font-weight:600; color:var(--vela-fg-bright); }
.zj-daytrades { display:flex; flex-direction:column; gap:2px; }
.zj-daytrades button { display:flex; gap:8px; justify-content:space-between; font:inherit; font-size:12px; color:var(--vela-fg); background:none; border:0; border-radius:var(--vela-radius-sm, 4px); padding:4px 6px; cursor:pointer; text-align:left; }
.zj-daytrades button:hover { background:var(--vela-hover); }
`;

const signed = (n: number): string => `${n > 0 ? '+' : n < 0 ? '−' : ''}${money(Math.abs(n))}`;
const toneClass = (n: number): string => (n > 0 ? 'zj-profit' : n < 0 ? 'zj-loss' : '');
const price = (n: number | null): string => (n === null ? '—' : n.toLocaleString('en-US', { maximumFractionDigits: 5 }));
const ratio = (n: number | null, digits = 2): string => (n === null ? '—' : n.toFixed(digits));
const pct = (n: number | null): string => (n === null ? '—' : `${(n * 100).toFixed(1)}%`);
const time = (t: number): string => new Date(t).toLocaleString('en-GB', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
const monthOf = (t: number): string => dayKey(t).slice(0, 7);
const shiftMonth = (month: string, by: number): string => {
    const [y, m] = month.split('-').map(Number) as [number, number];
    return monthOf(new Date(y, m - 1 + by, 15).getTime());
};
const card = (title: string, ...children: Array<Node | string>): HTMLElement => el('section', 'zj-card', el('h3', '', el('span', '', title)), ...children);

export interface JournalViewOptions {
    store: JournalStore;
    live: TradeFeed;
    header: SidePanelHeader;
    /** The chart of the workspace the panel belongs to. */
    chart(): Vela | undefined;
}

/** The journal in a panel body: an account's trades, their figures, a calendar, and notes. */
export function mountJournalView(body: HTMLElement, opts: JournalViewOptions): { open(): void; destroy(): void } {
    injectStyles('zentra-journal-style', STYLE);
    const { store, live, header } = opts;
    const offs: Array<() => void> = [];
    let account = '';
    let trades: JournalTrade[] = [];
    let selected: string | null = null;
    let month = monthOf(Date.now());
    let day = dayKey(Date.now());

    // ---- header: account, status, sync ----
    const status = el('span', 'zj-status');
    const selectHost = el('span');
    const syncButton = createButton({ text: 'Sync', variant: 'outline', size: 'sm', onClick: () => void sync() });
    header.slot.append(el('div', 'zj-head', selectHost, syncButton.el, status));
    let accountsShown = '';
    const renderAccounts = (): void => {
        const keys = Object.keys(store.data.accounts);
        const shown = keys.map((k) => `${k}=${store.data.accounts[k]!.alias ?? ''}`).join('|') + account;
        if (shown === accountsShown) return;
        accountsShown = shown;
        const options = keys.map((k) => {
            const a = store.data.accounts[k]!;
            return { value: k, label: `${a.alias ? `${a.alias} · ` : ''}${a.login} · ${a.server}` };
        });
        const select = createSelect({ options, value: account, size: 'sm', placeholder: 'No account yet', onValueChange: (v) => pick(v) });
        selectHost.replaceChildren(select.el);
    };

    // ---- pages ----
    const overview = el('div', 'zj-page');
    const tradesPage = el('div', 'zj-page');
    const calendarPage = el('div', 'zj-page');
    const tabs = createTabs({
        items: [
            { value: 'overview', label: 'Overview' },
            { value: 'trades', label: 'Trades' },
            { value: 'calendar', label: 'Calendar' },
        ],
        defaultValue: 'overview',
        variant: 'line',
    });
    tabs.panel('overview', overview);
    tabs.panel('trades', tradesPage);
    tabs.panel('calendar', calendarPage);
    const root = el('div', 'zj', el('div', 'zj-tabs', tabs.el), overview, tradesPage, calendarPage);
    body.append(root);

    // Overview: figures, equity, days, challenge.
    const statDefs = ['Net P&L', 'Win rate', 'Profit factor', 'Expectancy', 'Avg R', 'Max drawdown', 'Trades'] as const;
    const stats = statDefs.map((label) => createStat({ label }));
    const equity = createLineChart({ axes: true, xFormat: (x) => new Date(x).toLocaleDateString('en-GB', { day: '2-digit', month: 'short' }), yFormat: (y) => money(y), format: (p) => `${time(p.x)} · ${signed(p.y)}` });
    const daily = createBarChart({ axes: true, yFormat: (v) => money(v), labelFormat: (l) => l.slice(5), format: (d) => `${d.label} · ${signed(d.value)}` });
    const rulesBody = el('div', '', '');
    const rulesEdit = createButton({ text: 'Set rules', variant: 'ghost', size: 'xs', onClick: () => editRules() });
    const rulesCard = card('Challenge', rulesBody);
    rulesCard.querySelector('h3')!.append(rulesEdit.el);
    const overviewEmpty = el('div', 'zj-empty');
    overview.append(
        overviewEmpty,
        el('div', 'zj-stats', ...stats.map((s) => s.el)),
        card('Equity (net P&L)', el('div', 'zj-chart', equity.el)),
        card('Daily P&L, last 30 trading days', el('div', 'zj-chart', daily.el)),
        rulesCard,
    );

    const renderOverview = (): void => {
        const s = journalStats(trades);
        const has = trades.length > 0;
        overviewEmpty.hidden = has;
        overviewEmpty.textContent = account ? 'No closed trades on this account yet.' : 'Connect MetaTrader 5 with the ZentraBridge Expert Advisor, then press Sync.';
        for (const node of [...overview.children].slice(1, 4)) (node as HTMLElement).hidden = !has;
        const values: Array<[string, number]> = [
            [signed(s.net), s.net],
            [pct(s.winRate), 0],
            [ratio(s.profitFactor), 0],
            [s.expectancy === null ? '—' : signed(s.expectancy), s.expectancy ?? 0],
            [s.avgR === null ? '—' : `${ratio(s.avgR)}R`, s.avgR ?? 0],
            [s.maxDrawdown ? `−${money(s.maxDrawdown)}` : money(0), -s.maxDrawdown],
            [String(s.trades), 0],
        ];
        const subs = [`${store.data.accounts[account]?.currency ?? ''}`, `${s.wins} won · ${s.losses} lost`, '', 'per trade', '', '', ''];
        values.forEach(([text, sign], i) => stats[i]!.set(text, toneOf(sign), subs[i] || null));
        equity.setData(equityCurve(trades));
        const days = [...dailySummary(trades)].sort(([a], [b]) => a.localeCompare(b)).slice(-30);
        daily.setData(days.map(([label, d]) => ({ label, value: d.net, tone: d.net > 0 ? 'profit' : d.net < 0 ? 'loss' : 'muted' })));
        renderRules();
    };

    const renderRules = (): void => {
        const rules = store.data.accounts[account]?.rules;
        rulesCard.hidden = !account;
        rulesEdit.setText(rules ? 'Edit' : 'Set rules');
        if (!rules) {
            rulesBody.replaceChildren(el('div', 'zj-hint', 'Track a funded-account challenge: profit target, maximum loss and daily loss.'));
            return;
        }
        const p = ruleProgress(rules, trades);
        const row = (label: string, share: number, text: string, tone: 'profit' | 'loss'): HTMLElement => {
            const fill = el('i');
            fill.style.width = `${(share * 100).toFixed(1)}%`;
            const bar = attrs(el('div', 'zj-meter', fill), { 'data-tone': tone });
            return el('div', 'zj-rule', el('span', '', label), bar, el('b', '', text));
        };
        const today = dailySummary(trades).get(dayKey(Date.now()))?.net ?? 0;
        rulesBody.replaceChildren(
            row('Profit target', p.target, `${signed(p.profit)} / ${money(rules.profitTarget)}`, 'profit'),
            row('Max loss', p.maxLoss, `${money(Math.max(0, -p.profit))} / ${money(rules.maxLoss)}`, 'loss'),
            row('Daily loss', p.dailyLoss, `${money(Math.max(0, -today))} / ${money(rules.dailyLoss)}`, 'loss'),
            el('div', 'zj-hint', `Balance ${money(rules.startBalance + p.profit)} from ${money(rules.startBalance)}`),
        );
    };

    const editRules = (): void => {
        const current = store.data.accounts[account]?.rules;
        const fields: Array<[keyof PropRules, string]> = [
            ['startBalance', 'Starting balance'],
            ['profitTarget', 'Profit target'],
            ['maxLoss', 'Max loss'],
            ['dailyLoss', 'Daily loss'],
        ];
        const inputs = fields.map(([key, label]) => {
            const input = createNumberInput({ value: current?.[key] ?? 0, min: 0, emptyValue: 0, steppers: false });
            return { key, label, input };
        });
        const save = createButton({
            text: 'Save',
            size: 'sm',
            onClick: () => {
                const values = Object.fromEntries(inputs.map(({ key, input }) => [key, input.value])) as unknown as PropRules;
                store.update((d) => {
                    const a = d.accounts[account];
                    if (a) a.rules = values;
                });
            },
        });
        const clear = createButton({
            text: current ? 'Remove' : 'Cancel',
            variant: 'ghost',
            size: 'sm',
            onClick: () => {
                store.update((d) => {
                    const a = d.accounts[account];
                    if (a) delete a.rules;
                });
            },
        });
        rulesBody.replaceChildren(el('div', 'zj-form', ...inputs.map(({ label, input }) => el('label', '', label, input.el)), el('div', 'zj-pair', save.el, clear.el)));
    };

    // Trades: the table and the selected trade.
    const columns: DataTableColumn<JournalTrade>[] = [
        { id: 'closed', header: 'Closed', cell: (t) => time(t.closedAt), sort: (t) => t.closedAt },
        { id: 'symbol', header: 'Symbol', cell: (t) => t.symbol, sort: (t) => t.symbol },
        { id: 'side', header: 'Side', cell: (t) => (t.direction === 'long' ? 'Long' : 'Short'), sort: (t) => t.direction },
        { id: 'lots', header: 'Lots', align: 'end', cell: (t) => price(t.volume), sort: (t) => t.volume },
        { id: 'entry', header: 'Entry', align: 'end', cell: (t) => price(t.entry) },
        { id: 'exit', header: 'Exit', align: 'end', cell: (t) => price(t.exit) },
        { id: 'net', header: 'Net', align: 'end', cell: (t) => signed(t.net), sort: (t) => t.net, tone: (t) => (t.net > 0 ? 'profit' : t.net < 0 ? 'loss' : 'muted') },
        { id: 'r', header: 'R', align: 'end', cell: (t) => (t.r === null ? '—' : ratio(t.r)), sort: (t) => t.r ?? 0 },
        { id: 'tags', header: 'Tags', cell: (t) => (t.note.tags ?? []).join(', ') },
    ];
    const table = createDataTable<JournalTrade>({
        columns,
        rowKey: (t) => t.key,
        sort: { column: 'closed', dir: 'desc' },
        onRowClick: (t) => select(t.key),
        empty: () => el('div', 'zj-empty', 'No closed trades yet.'),
    });
    const detail = el('aside', 'zj-detail');
    detail.hidden = true;
    tradesPage.append(el('div', 'zj-split', el('div', 'zj-table', table.el), detail));

    const select = (key: string | null): void => {
        selected = key;
        renderDetail();
    };

    const renderDetail = (): void => {
        const t = trades.find((x) => x.key === selected);
        detail.hidden = !t;
        if (!t) return detail.replaceChildren();
        const note = (change: (n: NonNullable<(typeof store.data.trades)[string]>) => void): void =>
            store.update((d) => {
                const n = (d.trades[t.key] ??= {});
                change(n);
                if (!Object.values(n).some((v) => v !== undefined && v !== '' && !(Array.isArray(v) && !v.length))) delete d.trades[t.key];
            });
        const fact = (label: string, value: string): Node[] => [el('dt', '', label), el('dd', '', value)];
        const level = (label: string, key: 'sl' | 'tp', value: number | null): HTMLElement => {
            // An empty field reads 0: no level.
            const input = createNumberInput({
                value: value ?? 0,
                min: 0,
                emptyValue: 0,
                steppers: false,
                onChange: (v) =>
                    note((n) => {
                        if (v > 0) n[key] = v;
                        else delete n[key];
                    }),
            });
            return el('label', 'zj-field', label, input.el);
        };
        const notes = createTextArea({ value: t.note.notes ?? '', rows: 5, autoGrow: true, maxLines: 16, placeholder: 'Why you took it, how you managed it, what to repeat.', onChange: (v) => note((n) => (n.notes = v || undefined)) });
        const tags = createInput({
            size: 'sm',
            fill: true,
            value: (t.note.tags ?? []).join(', '),
            placeholder: 'A+, London, news',
            onChange: (v) =>
                note((n) => {
                    const list = [...new Set(v.split(',').map((s) => s.trim()).filter(Boolean))];
                    n.tags = list.length ? list : undefined;
                }),
        });
        const showOnChart = createButton({
            text: 'Show on chart',
            variant: 'outline',
            size: 'sm',
            onClick: () => {
                const chart = opts.chart();
                if (!chart) return;
                const pad = Math.max((t.closedAt - t.openedAt) * 1.5, 30 * 60_000);
                header.setMaximized(false);
                void chart.setMarket({ symbol: t.symbol, visibleRange: { from: t.openedAt - pad, to: t.closedAt + pad } });
            },
        });
        detail.replaceChildren(
            el('div', 'zj-title', t.symbol, el('small', '', `${t.direction === 'long' ? 'Long' : 'Short'} · ${price(t.volume)} lots`), el('b', toneClass(t.net), signed(t.net))),
            el('dl', 'zj-facts', ...fact('Opened', time(t.openedAt)), ...fact('Closed', time(t.closedAt)), ...fact('Entry', price(t.entry)), ...fact('Exit', price(t.exit)), ...fact('R', t.r === null ? '—' : `${ratio(t.r)}R`), ...fact('Position', String(t.position))),
            el('div', 'zj-pair', level('Stop loss', 'sl', t.sl), level('Take profit', 'tp', t.tp)),
            el('label', 'zj-field', 'Notes', notes.el),
            el('label', 'zj-field', 'Tags, comma separated', tags.el),
            el('div', 'zj-field', 'Pictures', shotsEditor(() => store.data.trades[t.key]?.shots, (shots) => note((n) => (n.shots = shots.length ? shots : undefined)))),
            showOnChart.el,
        );
    };

    // Calendar: the month's days and the chosen day.
    const monthLabel = el('span');
    const prev = createButton({ text: '‹', label: 'Previous month', variant: 'ghost', size: 'icon-sm', onClick: () => setMonth(shiftMonth(month, -1)) });
    const next = createButton({ text: '›', label: 'Next month', variant: 'ghost', size: 'icon-sm', onClick: () => setMonth(shiftMonth(month, 1)) });
    const grid = createMonthGrid({ month, today: dayKey(Date.now()), selected: day, onSelect: (d) => setDay(d) });
    const dayPane = el('section', 'zj-card zj-day');
    calendarPage.append(el('div', 'zj-cal', el('section', 'zj-card', el('div', 'zj-month', prev.el, monthLabel, next.el), grid.el), dayPane));

    const setMonth = (m: string): void => {
        month = m;
        grid.setMonth(m);
        renderCalendar();
    };
    const setDay = (d: string): void => {
        day = d;
        grid.setSelected(d);
        renderDay();
    };
    const renderCalendar = (): void => {
        monthLabel.textContent = new Date(`${month}-15T12:00:00`).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
        const days: Record<string, MonthGridDay> = {};
        for (const [key, d] of dailySummary(trades)) {
            if (!key.startsWith(month)) continue;
            days[key] = { value: signed(d.net), detail: `${d.trades} trade${d.trades === 1 ? '' : 's'} · ${Math.round((d.wins / d.trades) * 100)}%`, tone: d.net > 0 ? 'profit' : d.net < 0 ? 'loss' : 'neutral' };
        }
        for (const key of Object.keys(store.data.days)) if (key.startsWith(month) && !days[key]) days[key] = { detail: 'Note' };
        grid.setDays(days);
    };
    const renderDay = (): void => {
        const mine = trades.filter((t) => dayKey(t.closedAt) === day);
        const net = mine.reduce((s, t) => s + t.net, 0);
        const setDayNote = (change: (n: NonNullable<(typeof store.data.days)[string]>) => void): void =>
            store.update((d) => {
                const n = (d.days[day] ??= {});
                change(n);
                if (!n.note && !n.shots?.length) delete d.days[day];
            });
        const note = createTextArea({ value: store.data.days[day]?.note ?? '', rows: 5, autoGrow: true, maxLines: 16, placeholder: 'Plan, bias, how the day went.', onChange: (v) => setDayNote((n) => (n.note = v || undefined)) });
        const list = el(
            'div',
            'zj-daytrades',
            ...mine.map((t) => {
                const row = el('button', { type: 'button' }, el('span', '', `${new Date(t.closedAt).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })} ${t.symbol} ${t.direction === 'long' ? 'Long' : 'Short'}`), el('span', toneClass(t.net), signed(t.net)));
                row.addEventListener('click', () => {
                    tabs.setValue('trades');
                    overview.hidden = calendarPage.hidden = true;
                    tradesPage.hidden = false;
                    select(t.key);
                });
                return row;
            }),
        );
        dayPane.replaceChildren(
            el('h3', '', el('span', '', new Date(`${day}T12:00:00`).toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' })), el('span', toneClass(net), mine.length ? signed(net) : '')),
            mine.length ? list : el('div', 'zj-hint', 'No trades closed this day.'),
            el('label', 'zj-field', 'Day note', note.el),
            el('div', 'zj-field', 'Pictures', shotsEditor(() => store.data.days[day]?.shots, (shots) => setDayNote((n) => (n.shots = shots.length ? shots : undefined)))),
        );
    };

    /** Pictures: add from a file, paste or drop one in, open one large, remove one. */
    function shotsEditor(get: () => Shot[] | undefined, set: (shots: Shot[]) => void): HTMLElement {
        const box = attrs(el('div', { className: 'zj-shots', tabIndex: 0 }), { 'aria-label': 'Pictures: paste or drop an image here' });
        const file = el('input', { type: 'file', accept: 'image/*', multiple: true, hidden: true });
        const add = createButton({ text: 'Add picture', variant: 'outline', size: 'xs', onClick: () => file.click() });
        const addFiles = async (files: Iterable<File>): Promise<void> => {
            for (const f of files) {
                if (!f.type.startsWith('image/')) continue;
                try {
                    const shot = await store.saveShot(f);
                    set([...(get() ?? []), shot]);
                } catch (error) {
                    console.error('The picture could not be saved:', error);
                }
            }
            paint();
        };
        const paint = (): void => {
            const thumbs = (get() ?? []).map((shot) => {
                const img = el('img', { alt: shot.name });
                void store.shotUrl(shot.file).then((url) => (img.src = url));
                const open = attrs(el('button', { type: 'button', className: 'zj-shot', title: shot.name }, img), { 'aria-label': `Open ${shot.name}` });
                open.addEventListener('click', () => {
                    const viewer = el('div', 'zj-viewer', el('img', { src: img.src, alt: shot.name }));
                    const close = (): void => {
                        viewer.remove();
                        removeEventListener('keydown', onKey, true);
                    };
                    const onKey = (e: KeyboardEvent): void => {
                        if (e.key === 'Escape') close();
                    };
                    viewer.addEventListener('click', close);
                    addEventListener('keydown', onKey, true);
                    root.append(viewer);
                });
                const remove = attrs(el('button', { type: 'button', className: 'zj-shot-x', textContent: '×' }), { 'aria-label': `Remove ${shot.name}` });
                remove.addEventListener('click', (e) => {
                    e.stopPropagation();
                    set((get() ?? []).filter((s) => s.file !== shot.file));
                    store.removeShot(shot.file);
                    paint();
                });
                open.append(remove);
                return open;
            });
            box.replaceChildren(...thumbs, add.el, file, el('span', 'zj-hint', 'or paste / drop an image'));
        };
        file.addEventListener('change', () => void addFiles(file.files ?? []).then(() => (file.value = '')));
        box.addEventListener('paste', (e) => void addFiles([...(e.clipboardData?.files ?? [])]));
        box.addEventListener('dragover', (e) => {
            e.preventDefault();
            box.dataset.drop = '';
        });
        box.addEventListener('dragleave', () => delete box.dataset.drop);
        box.addEventListener('drop', (e) => {
            e.preventDefault();
            delete box.dataset.drop;
            void addFiles([...(e.dataTransfer?.files ?? [])]);
        });
        paint();
        return box;
    }

    // ---- data flow ----
    const connectedKey = (): string => {
        const a = live.snapshot?.account;
        return a ? accountKey(a.login, a.server) : '';
    };
    const pick = (key: string): void => {
        if (key === account) return;
        account = key;
        selected = null;
        render();
        renderDetail();
    };
    /** The trades the day pane was built for. */
    let shownDay: string | null = null;
    const render = (): void => {
        if (!account || !store.data.accounts[account]) account = connectedKey() in store.data.accounts ? connectedKey() : (Object.keys(store.data.accounts)[0] ?? '');
        trades = accountTrades(store.data, account);
        renderAccounts();
        renderOverview();
        table.setRows(trades);
        renderCalendar();
        // The day pane holds a note being typed: rebuild it only when its trades changed.
        const dayTrades = trades.filter((t) => dayKey(t.closedAt) === day).map((t) => t.key).join();
        if (dayTrades !== shownDay) {
            shownDay = dayTrades;
            renderDay();
        }
        if (selected && !trades.some((t) => t.key === selected)) select(null);
    };
    offs.push(store.on(render));

    let syncedOnce = false;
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
            if (!syncedOnce || !account) pick(accountKey(a.login, a.server));
            syncedOnce = true;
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

    void store.ready.then(render);
    return {
        open() {
            if (!header.maximized) header.setMaximized(true);
            opened = true;
            void store.ready.then(sync);
        },
        destroy() {
            clearTimeout(timer);
            for (const off of offs) off();
            table.destroy();
            equity.destroy();
            daily.destroy();
            grid.destroy();
            tabs.destroy();
            root.remove();
        },
    };
}
