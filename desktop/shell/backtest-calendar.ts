/**
 * Full-width 53-week Trading Calendar heatmap for the Backtest Performance tab.
 * Supports toggling between Daily P&L (green/red intensity) and Trade Count (accent intensity),
 * wraps cleanly on narrow sidebars with zero text clipping, and surfaces Best/Worst/Avg day stats.
 */
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { buildActivity } from '../journal/activity';
import type { JournalTrade } from '../journal/model';
import { shortDay, signed } from '../journal/ui';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import type { ChartTooltip } from './backtest-charts';

export interface TradingCalendarCard {
    el: HTMLElement;
    update(trades: readonly JournalTrade[], endMs?: number): void;
    destroy(): void;
}

export function createTradingCalendarCard(tip: ChartTooltip): TradingCalendarCard {
    let mode: 'pnl' | 'count' = 'pnl';
    let lastTrades: readonly JournalTrade[] = [];
    let lastEnd: number | undefined;

    const summaryEl = el('span', 'zb-cal-meta');
    const modeToggle = createToggleGroup({
        items: [
            { value: 'pnl', label: 'Daily P&L' },
            { value: 'count', label: 'Trade Count' },
        ],
        defaultValue: 'pnl',
        size: 'sm',
        label: 'Calendar mode',
        onValueChange: (v) => {
            if (v !== 'pnl' && v !== 'count') return;
            mode = v;
            render();
        },
    });

    const head = el(
        'div',
        'zb-cal-head',
        el('div', 'zb-cal-title-wrap', el('span', 'zb-cal-title', 'Trading Calendar'), summaryEl),
        modeToggle.el,
    );

    const monthsRow = el('div', 'zb-cal-months');
    const daysCol = el('div', 'zb-cal-days', el('span', '', 'Mon'), el('span', '', 'Wed'), el('span', '', 'Fri'));
    const cellsGrid = el('div', 'zb-cal-cells');
    const board = el('div', 'zb-cal-board', el('span'), monthsRow, daysCol, cellsGrid);
    const wrap = el('div', 'zb-cal-wrap', board);
    const statsFoot = el('div', 'zb-cal-stats');
    const legendFoot = el('div', 'zb-cal-legend');
    const foot = el('div', 'zb-cal-foot', statsFoot, legendFoot);

    const root = el('section', 'zj-card zb-cal-card', head, wrap, foot);

    const render = () => {
        const m = buildActivity(lastTrades, { end: lastEnd, weeks: 53 });
        let greenDays = 0;
        let redDays = 0;
        let bestDay = 0;
        let worstDay = 0;
        let sumNet = 0;
        let maxAbsNet = 0;

        for (const c of m.cells) {
            if (c.trades <= 0) continue;
            sumNet += c.net;
            if (c.net > 0) greenDays += 1;
            else if (c.net < 0) redDays += 1;
            if (c.net > bestDay) bestDay = c.net;
            if (c.net < worstDay) worstDay = c.net;
            if (Math.abs(c.net) > maxAbsNet) maxAbsNet = Math.abs(c.net);
        }
        const avgDay = m.activeDays > 0 ? sumNet / m.activeDays : 0;

        summaryEl.replaceChildren(
            el('strong', '', String(m.activeDays)),
            ` active ${m.activeDays === 1 ? 'day' : 'days'} · `,
            el('strong', 'zj-profit', String(greenDays)),
            ' green / ',
            el('strong', 'zj-loss', String(redDays)),
            ' red · Best streak ',
            el('strong', '', `${m.bestStreak}d`),
        );

        monthsRow.style.setProperty('--zb-cal-cols', String(m.weeks));
        cellsGrid.style.setProperty('--zb-cal-cols', String(m.weeks));

        monthsRow.replaceChildren(
            ...m.months.map((mo) => {
                const s = el('span', '', mo.label);
                s.style.gridColumn = `${mo.col + 1} / span 4`;
                return s;
            }),
        );

        const pnlLevel = (net: number): 1 | 2 | 3 => {
            if (maxAbsNet <= 0) return 1;
            const ratio = Math.abs(net) / maxAbsNet;
            return ratio < 0.33 ? 1 : ratio < 0.67 ? 2 : 3;
        };

        cellsGrid.replaceChildren(
            ...m.cells.map((c) => {
                const cell = el('span', 'zb-cal-cell');
                cell.style.gridColumn = String(c.col + 1);
                cell.style.gridRow = String(c.row + 1);
                if (c.trades <= 0) {
                    cell.dataset.kind = 'empty';
                } else if (mode === 'count') {
                    cell.dataset.kind = 'count';
                    cell.dataset.level = String(c.level);
                } else {
                    cell.dataset.kind = c.net >= 0 ? 'profit' : 'loss';
                    cell.dataset.level = String(pnlLevel(c.net));
                }
                cell.addEventListener('mouseenter', (e) => {
                    tip.show(
                        e,
                        c.trades
                            ? [
                                  { text: shortDay(c.day), tone: 'muted' },
                                  {
                                      text: `${c.trades} ${c.trades === 1 ? 'trade' : 'trades'} · ${signed(c.net)}`,
                                      tone: c.net > 0 ? 'profit' : c.net < 0 ? 'loss' : undefined,
                                      bold: true,
                                  },
                              ]
                            : [
                                  { text: shortDay(c.day), tone: 'muted' },
                                  { text: 'No trades' },
                              ],
                    );
                });
                cell.addEventListener('mouseleave', () => tip.hide());
                return cell;
            }),
        );

        statsFoot.replaceChildren(
            el('span', '', 'Best day: ', el('strong', bestDay > 0 ? 'zj-profit' : '', bestDay > 0 ? signed(bestDay) : money(0))),
            el('span', '', 'Worst day: ', el('strong', worstDay < 0 ? 'zj-loss' : '', worstDay < 0 ? signed(worstDay) : money(0))),
            el('span', '', 'Avg active day: ', el('strong', avgDay > 0 ? 'zj-profit' : avgDay < 0 ? 'zj-loss' : '', signed(avgDay))),
        );

        if (mode === 'pnl') {
            const sw = (kind: string, lvl?: string) => {
                const i = el('i', 'zb-cal-swatch');
                i.dataset.kind = kind;
                if (lvl) i.dataset.level = lvl;
                return i;
            };
            legendFoot.replaceChildren(el('span', '', 'Loss'), sw('loss', '3'), sw('loss', '1'), sw('empty'), sw('profit', '1'), sw('profit', '3'), el('span', '', 'Profit'));
        } else {
            const sw = (lvl: number) => {
                const i = el('i', 'zb-cal-swatch');
                i.dataset.kind = lvl === 0 ? 'empty' : 'count';
                if (lvl > 0) i.dataset.level = String(lvl);
                return i;
            };
            legendFoot.replaceChildren(el('span', '', 'Less'), sw(0), sw(1), sw(2), sw(3), sw(4), el('span', '', 'More'));
        }

        requestAnimationFrame(() => {
            wrap.scrollLeft = wrap.scrollWidth;
        });
    };

    return {
        el: root,
        update(trades, endMs) {
            lastTrades = trades;
            lastEnd = endMs;
            render();
        },
        destroy() {
            modeToggle.destroy();
        },
    };
}
