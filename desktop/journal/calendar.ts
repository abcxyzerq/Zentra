import { createButton } from '@luxalgo/vela-ui/button';
import { createLineChart } from '@luxalgo/vela-ui/line-chart';
import { createMonthGrid, type MonthGridDay } from '@luxalgo/vela-ui/month-grid';
import { createTextArea } from '@luxalgo/vela-ui/text-area';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import { dailySummary, dayKey, equityCurve, journalStats, type DayNote, type JournalTrade } from './model';
import { card, clock, label, longDay, pct, rr, shotsEditor, sideLabel, signed, toneClass, type JournalCtx, type JournalPage } from './ui';

const monthOf = (t: number): string => dayKey(t).slice(0, 7);
const shiftMonth = (month: string, by: number): string => {
    const [y, m] = month.split('-').map(Number) as [number, number];
    return monthOf(new Date(y, m - 1 + by, 15).getTime());
};
const chip = (name: string, value: string, cls = ''): HTMLElement => el('div', 'zj-chip', el('span', '', name), el('b', cls, value));

/** The calendar: a month of daily results with its totals, and the chosen day's trades, plan and notes. */
export function createCalendarPage(ctx: JournalCtx): JournalPage {
    let month = monthOf(Date.now());
    let day = dayKey(Date.now());

    const monthLabel = el('strong');
    const prev = createButton({ icon: 'chevron-left', label: 'Previous month', variant: 'ghost', size: 'icon-sm', onClick: () => setMonth(shiftMonth(month, -1)) });
    const next = createButton({ icon: 'chevron-right', label: 'Next month', variant: 'ghost', size: 'icon-sm', onClick: () => setMonth(shiftMonth(month, 1)) });
    const thisMonth = createButton({ text: 'Today', variant: 'outline', size: 'xs', onClick: () => (setMonth(monthOf(Date.now())), setDay(dayKey(Date.now()))) });
    const chips = el('div', 'zj-chips');
    const grid = createMonthGrid({ month, today: dayKey(Date.now()), selected: day, onSelect: (d) => setDay(d) });
    const weeks = el('div', 'zj-weeks');
    const intraday = createLineChart({ axes: true, xFormat: (x) => clock(x), yFormat: (y) => money(y), format: (p) => `${clock(p.x)} · ${signed(p.y)}` });
    const dayHead = el('div');
    const dayBody = el('div', 'zj-rows');
    const dayChart = el('div', 'zj-chart-sm', intraday.el);
    const dayNotes = el('div', 'zj-rows');
    const page = el(
        'div',
        'zj-page',
        el(
            'div',
            'zj-cal',
            el('div', 'zj-main', card('', el('div', 'zj-month', monthLabel, thisMonth.el, prev.el, next.el), chips, grid.el), card('', label('Weeks'), weeks)),
            el('aside', 'zj-rail', card('', dayHead, dayBody, dayChart), card('', dayNotes)),
        ),
    );

    const setMonth = (m: string): void => {
        month = m;
        grid.setMonth(m);
        renderMonth();
    };
    const setDay = (d: string): void => {
        day = d;
        grid.setSelected(d);
        renderDay(true);
    };

    const renderMonth = (): void => {
        monthLabel.textContent = new Date(`${month}-15T12:00:00`).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
        const trades = ctx.trades().filter((t) => dayKey(t.closedAt).startsWith(month));
        const summary = dailySummary(trades);
        const days: Record<string, MonthGridDay> = {};
        for (const [key, d] of summary) days[key] = { value: signed(d.net), detail: `${d.trades} trade${d.trades === 1 ? '' : 's'} · ${Math.round((d.wins / d.trades) * 100)}%`, tone: d.net > 0 ? 'profit' : d.net < 0 ? 'loss' : 'neutral' };
        for (const [key, n] of Object.entries(ctx.store.data.days)) if (key.startsWith(month) && !days[key] && (n.note || n.plan || n.shots?.length)) days[key] = { detail: 'Note' };
        grid.setDays(days);

        const s = journalStats(trades);
        const green = [...summary.values()].filter((d) => d.net > 0).length;
        chips.replaceChildren(
            chip('Net P&L', signed(s.net), toneClass(s.net)),
            chip('Trading days', String(summary.size)),
            chip('Green / red', `${green} / ${summary.size - green}`),
            chip('Win rate', pct(s.winRate)),
            chip('Trades', String(s.trades)),
            chip('Best day', s.bestDay ? signed(s.bestDay.net) : '—', toneClass(s.bestDay?.net ?? 0)),
        );

        // Weeks run Monday to Sunday; a week that spans two months counts only this month's days.
        const byWeek = new Map<string, { net: number; days: number; trades: number }>();
        for (const [key, d] of summary) {
            const date = new Date(`${key}T12:00:00`);
            const monday = dayKey(date.getTime() - ((date.getDay() + 6) % 7) * 86_400_000);
            const w = byWeek.get(monday) ?? { net: 0, days: 0, trades: 0 };
            w.net += d.net;
            w.days += 1;
            w.trades += d.trades;
            byWeek.set(monday, w);
        }
        const list = [...byWeek].sort(([a], [b]) => a.localeCompare(b));
        weeks.replaceChildren(
            ...list.map(([monday, w], i) =>
                el('div', 'zj-week', el('span', '', `Week ${i + 1} · from ${new Date(`${monday}T12:00:00`).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })}`), el('b', toneClass(w.net), signed(w.net)), el('span', '', `${w.days} day${w.days === 1 ? '' : 's'} · ${w.trades} trades`)),
            ),
        );
        if (!list.length) weeks.replaceChildren(el('div', 'zj-hint', 'No trades this month.'));
    };

    const renderDay = (force = false): void => {
        const mine: JournalTrade[] = ctx.trades().filter((t) => dayKey(t.closedAt) === day);
        const s = journalStats(mine);
        dayHead.replaceChildren(label(longDay(day), el('span', toneClass(s.net), mine.length ? signed(s.net) : '')));
        dayChart.hidden = mine.length < 2;
        intraday.setData(equityCurve(mine));
        const rows = mine.map((t) => {
            const row = el('button', { type: 'button' }, el('b', '', `${t.symbol} · ${sideLabel(t).toLowerCase()}`), el('span', toneClass(t.net), signed(t.net)), el('small', '', `${clock(t.openedAt)} → ${clock(t.closedAt)}${t.r === null ? '' : ` · ${rr(t.r)}`}`));
            row.addEventListener('click', () => ctx.openTrade(t.key));
            return row;
        });
        dayBody.replaceChildren(
            ...(mine.length
                ? [el('div', 'zj-chips', chip('Trades', String(s.trades)), chip('Win rate', pct(s.winRate)), chip('Profit factor', s.profitFactor === null ? '—' : s.profitFactor.toFixed(2))), el('div', 'zj-list', ...rows)]
                : [el('div', 'zj-hint', 'No trades closed this day.')]),
        );
        // The plan and note may hold what is being typed: leave them while they have focus.
        if (!force && dayNotes.contains(document.activeElement)) return;
        const set = (change: (n: DayNote) => void): void => ctx.updateDay(day, change);
        const notes = ctx.store.data.days[day];
        const plan = createTextArea({ value: notes?.plan ?? '', rows: 2, autoGrow: true, maxLines: 10, placeholder: 'Bias, levels, what you wait for.', onChange: (v) => set((n) => (n.plan = v || undefined)) });
        const note = createTextArea({ value: notes?.note ?? '', rows: 4, autoGrow: true, maxLines: 16, placeholder: 'How the day went, what to keep, what to drop.', onChange: (v) => set((n) => (n.note = v || undefined)) });
        dayNotes.replaceChildren(
            el('label', 'zj-field', 'Session plan', plan.el),
            el('label', 'zj-field', 'Day review', note.el),
            el('div', 'zj-field', 'Pictures', shotsEditor(ctx, () => ctx.store.data.days[day]?.shots, (shots) => set((n) => (n.shots = shots.length ? shots : undefined)))),
        );
    };

    return {
        el: page,
        render() {
            renderMonth();
            renderDay();
        },
        destroy() {
            grid.destroy();
            intraday.destroy();
        },
    };
}
