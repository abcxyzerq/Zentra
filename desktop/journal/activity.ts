import { el } from '../lib/dom';
import { dailySummary, dayKey, type JournalTrade } from './model';
import { card, label, shortDay, signed } from './ui';

export interface ActivityCell {
    day: string;
    col: number;
    /** 0 = Monday … 6 = Sunday. */
    row: number;
    trades: number;
    net: number;
    level: 0 | 1 | 2 | 3 | 4;
}

export interface ActivityMonth {
    label: string;
    col: number;
}

export interface ActivityModel {
    weeks: number;
    cells: ActivityCell[];
    months: ActivityMonth[];
    activeDays: number;
    streak: number;
    bestStreak: number;
}

export interface ActivityOptions {
    /** Window end timestamp (epoch ms). Defaults to now. */
    end?: number;
    /** Number of week columns to render (default 53, ~1 year). */
    weeks?: number;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;

/** Local calendar day key from a `Date`. */
const localKey = (d: Date): string =>
    `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Monday-first weekday index (0 = Mon … 6 = Sun). */
const monDay = (d: Date): number => (d.getDay() + 6) % 7;

/**
 * Computes a Monday-first rolling activity calendar over `weeks` weeks ending on `end`,
 * with active-day count, current streak ending on `end`, longest streak in the window,
 * month labels, and 0..4 intensity levels scaled to the busiest day in the window.
 */
export function buildActivity(trades: readonly JournalTrade[], opts: ActivityOptions = {}): ActivityModel {
    const weeks = Math.max(1, Math.round(opts.weeks ?? 53));
    const endSrc = new Date(opts.end ?? Date.now());
    const endDate = new Date(endSrc.getFullYear(), endSrc.getMonth(), endSrc.getDate());
    const endMon = new Date(endDate.getFullYear(), endDate.getMonth(), endDate.getDate() - monDay(endDate));
    const startDate = new Date(endMon.getFullYear(), endMon.getMonth(), endMon.getDate() - (weeks - 1) * 7);

    const byDay = dailySummary(trades);
    const raw: Array<{ day: string; col: number; row: number; trades: number; net: number }> = [];
    const months: ActivityMonth[] = [];
    let lastMonth = -1;
    let lastMonthCol = -99;
    let maxTrades = 0;
    let activeDays = 0;
    let run = 0;
    let bestStreak = 0;

    for (let i = 0; ; i++) {
        const d = new Date(startDate.getFullYear(), startDate.getMonth(), startDate.getDate() + i);
        if (d > endDate) break;
        const col = Math.floor(i / 7);
        const row = i % 7;
        const key = localKey(d);
        const summary = byDay.get(key);
        const count = summary?.trades ?? 0;
        const net = summary?.net ?? 0;
        if (count > 0) {
            activeDays += 1;
            run += 1;
            if (run > bestStreak) bestStreak = run;
            if (count > maxTrades) maxTrades = count;
        } else {
            run = 0;
        }
        // Label the first column and each subsequent month transition with enough horizontal breathing room.
        const m = d.getMonth();
        if (m !== lastMonth && (row === 0 || i === 0 || d.getDate() === 1)) {
            if (col - lastMonthCol >= 3) {
                months.push({ label: MONTHS[m]!, col });
                lastMonth = m;
                lastMonthCol = col;
            }
        }
        raw.push({ day: key, col, row, trades: count, net });
    }

    const levelOf = (count: number): 0 | 1 | 2 | 3 | 4 => {
        if (count <= 0 || maxTrades <= 0) return 0;
        if (maxTrades <= 4) return Math.min(4, count) as 1 | 2 | 3 | 4;
        return Math.min(4, Math.max(1, Math.ceil((count / maxTrades) * 4))) as 1 | 2 | 3 | 4;
    };

    const cells: ActivityCell[] = raw.map((c) => ({ ...c, level: levelOf(c.trades) }));
    const streak = run;
    return { weeks, cells, months, activeDays, streak, bestStreak };
}

export interface ActivityCard {
    el: HTMLElement;
    update(trades: readonly JournalTrade[], opts?: ActivityOptions): void;
}

/**
 * Shared Activity heatmap card used in both Journal Overview and Backtest Report.
 */
export function createActivityCard(): ActivityCard {
    const meta = el('span', 'zj-act-meta');
    const monthsRow = el('div', 'zj-act-months');
    const daysCol = el('div', 'zj-act-days', el('span', '', 'Mon'), el('span', '', 'Wed'), el('span', '', 'Fri'));
    const cellsGrid = el('div', 'zj-act-cells');
    const board = el('div', 'zj-act-board', el('span'), monthsRow, daysCol, cellsGrid);
    const wrap = el('div', 'zj-act-wrap', board);
    const legend = el(
        'div',
        'zj-act-foot',
        el('span', '', 'Less'),
        ...([0, 1, 2, 3, 4] as const).map((lvl) => {
            const sq = el('i', 'zj-act-swatch');
            sq.dataset.level = String(lvl);
            return sq;
        }),
        el('span', '', 'More'),
    );
    const root = card('zj-act', label('Activity', meta), wrap, legend);

    return {
        el: root,
        update(trades, opts) {
            const m = buildActivity(trades, opts);
            const windowLabel = opts?.end !== undefined && dayKey(opts.end) !== dayKey(Date.now()) ? 'in the last year of range' : 'in the last year';
            meta.textContent = `${m.activeDays} active ${m.activeDays === 1 ? 'day' : 'days'} ${windowLabel} · streak ${m.streak} · best ${m.bestStreak}`;

            monthsRow.style.setProperty('--zj-act-cols', String(m.weeks));
            cellsGrid.style.setProperty('--zj-act-cols', String(m.weeks));

            monthsRow.replaceChildren(
                ...m.months.map((mo) => {
                    const s = el('span', '', mo.label);
                    s.style.gridColumn = String(mo.col + 1);
                    return s;
                }),
            );

            cellsGrid.replaceChildren(
                ...m.cells.map((c) => {
                    const cell = el('span', 'zj-act-cell');
                    cell.dataset.level = String(c.level);
                    cell.style.gridColumn = String(c.col + 1);
                    cell.style.gridRow = String(c.row + 1);
                    cell.title = c.trades
                        ? `${shortDay(c.day)} · ${c.trades} ${c.trades === 1 ? 'trade' : 'trades'} · ${signed(c.net)}`
                        : `${shortDay(c.day)} · No trades`;
                    return cell;
                }),
            );
            // When the card is narrow and scrolls horizontally, start at the latest weeks where recent activity lives.
            requestAnimationFrame(() => {
                wrap.scrollLeft = wrap.scrollWidth;
            });
        },
    };
}
