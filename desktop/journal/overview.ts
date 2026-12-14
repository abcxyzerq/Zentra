import { createBarChart } from '@luxalgo/vela-ui/bar-chart';
import { createButton } from '@luxalgo/vela-ui/button';
import { createLineChart } from '@luxalgo/vela-ui/line-chart';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createTextArea } from '@luxalgo/vela-ui/text-area';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import { breakdown, dailySummary, dayKey, equityCurve, journalStats, ruleProgress, type PropRules } from './model';
import { createActivityCard } from './activity';
import { bigMoney, card, clock, duration, label, meter, pct, ratio, rr, shortDay, sideLabel, signed, tone, toneClass, when, type JournalCtx, type JournalPage } from './ui';

/** The overview: the account's net P&L and curve, its figures, its days and hours, and today beside them. */
export function createOverview(ctx: JournalCtx, goTo: (tab: 'trades' | 'calendar') => void): JournalPage {
    const { store } = ctx;

    // ---- hero ----
    const heroFigure = el('div');
    const heroSub = el('div', 'zj-sub');
    const equity = createLineChart({
        axes: true,
        xFormat: (x) => new Date(x).toLocaleDateString('en-GB', { day: '2-digit', month: 'short' }),
        yFormat: (y) => money(y),
        format: (p) => `${when(p.x)} · ${signed(p.y)}`,
    });
    const hero = card('zj-hero', el('div', '', label('Net P&L'), heroFigure, heroSub), el('div', 'zj-hero-chart', equity.el));

    // ---- figures ----
    const tiles = el('div', 'zj-tiles');
    const daily = createBarChart({ axes: true, yFormat: (v) => money(v), labelFormat: (l) => l.slice(5), format: (d) => `${shortDay(d.label)} · ${signed(d.value)}` });
    const hourly = createBarChart({ axes: true, yFormat: (v) => money(v), labelFormat: (l) => l.slice(0, 2), format: (d) => `${d.label} · ${signed(d.value)}` });
    const activity = createActivityCard();
    const toCalendar = createButton({ text: 'Calendar →', variant: 'ghost', size: 'xs', onClick: () => goTo('calendar') });
    const empty = el('div', 'zj-empty');

    // ---- today ----
    const plan = createTextArea({ rows: 3, autoGrow: true, maxLines: 10, placeholder: 'Bias, levels, what you wait for.', onChange: (v) => ctx.updateDay(dayKey(Date.now()), (n) => (n.plan = v || undefined)) });
    const todayBody = el('div', 'zj-rows');
    const accountBody = el('div', 'zj-rows');
    const rulesButton = createButton({ text: 'Set rules', variant: 'ghost', size: 'xs', onClick: () => editRules() });
    const recentList = el('div', 'zj-list');
    const toTrades = createButton({ text: 'All trades →', variant: 'ghost', size: 'xs', onClick: () => goTo('trades') });
    /** The account whose rules form is open, or ''. */
    let editing = '';

    const main = el(
        'div',
        'zj-main',
        hero,
        empty,
        el('h3', 'zj-label zj-section', el('span', '', 'Performance')),
        tiles,
        el('h3', 'zj-label zj-section', el('span', '', 'P&L over time'), toCalendar.el),
        el('div', 'zj-pair-charts', card('', label('Daily P&L, last 30 trading days'), el('div', 'zj-chart', daily.el)), card('', label('P&L by hour opened'), el('div', 'zj-chart', hourly.el))),
        activity.el,
    );
    const rail = el(
        'aside',
        'zj-rail',
        card('', label('Session plan'), plan.el),
        card('', label('Today'), todayBody),
        card('', label('Account', rulesButton.el), accountBody),
        card('', label('Recent trades', toTrades.el), recentList),
    );
    const page = el('div', 'zj-page', el('div', 'zj-cols', main, rail));

    const tile = (name: string, value: string, sub: string, valueClass = '', extra?: Node, onClick?: () => void): HTMLElement => {
        const node = el(onClick ? 'button' : 'div', 'zj-card zj-tile', el('h3', 'zj-label', el('span', '', name)), el('div', `zj-tile-v ${valueClass}`, value), extra ?? '', el('div', 'zj-tile-s', sub));
        if (onClick) {
            (node as HTMLButtonElement).type = 'button';
            node.addEventListener('click', onClick);
        }
        return node;
    };

    const renderFigures = (): void => {
        const trades = ctx.trades();
        const s = journalStats(trades);
        const has = trades.length > 0;
        empty.hidden = has;
        if (!has) {
            empty.replaceChildren(
                el('h2', '', ctx.account() ? 'No closed trades yet' : 'Your journal is empty'),
                ctx.account() ? 'Trades this account closes show here.' : 'Log in to an account in MetaTrader 5 with the ZentraBridge Expert Advisor running.',
            );
        }
        for (const node of main.children) if (node !== hero && node !== empty) (node as HTMLElement).hidden = !has;
        heroFigure.replaceChildren(bigMoney(s.net));
        const first = trades[trades.length - 1];
        const last = trades[0];
        heroSub.replaceChildren(
            ...(has
                ? [el('div', '', `${shortDay(dayKey(first!.closedAt))} → ${shortDay(dayKey(last!.closedAt))}`), el('div', '', `${s.trades} trades (${s.wins}W / ${s.losses}L) · ${signed(s.expectancy ?? 0)} per trade`)]
                : [el('div', '', `${ctx.currency()} · no trades`)]),
        );
        equity.setData(equityCurve(trades));

        const days = [...dailySummary(trades)];
        const green = days.filter(([, d]) => d.net > 0).length;
        const scale = Math.max(s.avgWin ?? 0, -(s.avgLoss ?? 0)) || 1;
        const bars = el('div', 'zj-scale');
        for (const [v, color] of [
            [s.avgWin ?? 0, 'var(--zj-profit)'],
            [-(s.avgLoss ?? 0), 'var(--zj-loss)'],
        ] as const) {
            const bar = el('i');
            bar.style.width = `${(v / scale) * 100}%`;
            bar.style.background = color;
            bars.append(bar);
        }
        const streak = s.streak > 0 ? `${s.streak} win${s.streak > 1 ? 's' : ''}` : s.streak < 0 ? `${-s.streak} loss${s.streak < -1 ? 'es' : ''}` : '—';
        tiles.replaceChildren(
            tile('Win rate', pct(s.winRate), `${s.wins} wins · ${s.losses} losses`, '', meter(s.winRate ?? 0)),
            tile('Profit factor', ratio(s.profitFactor), 'gross win ÷ gross loss'),
            tile('Avg win / loss', s.avgWin !== null && s.avgLoss ? ratio(s.avgWin / -s.avgLoss) : '—', `${money(s.avgWin ?? 0)} / ${money(-(s.avgLoss ?? 0))}`, '', bars),
            tile('Expectancy', s.expectancy === null ? '—' : signed(s.expectancy), 'net per trade', toneClass(s.expectancy ?? 0)),
            tile('Avg R', rr(s.avgR), 'on trades with a stop', toneClass(s.avgR ?? 0)),
            tile('Max drawdown', s.maxDrawdown ? `−${money(s.maxDrawdown)}` : money(0), 'from an equity peak', s.maxDrawdown ? 'zj-loss' : ''),
            tile('Day win %', pct(s.dayWinRate), `${green} green · ${days.length - green} red days`, '', meter(s.dayWinRate ?? 0)),
            tile('Streak', streak, `best ${s.longestWinStreak}W · worst ${s.longestLossStreak}L`, toneClass(s.streak)),
            tile('Avg hold', duration(s.avgHoldMs), 'first entry to last exit'),
            tile('Best day', s.bestDay ? signed(s.bestDay.net) : '—', s.worstDay ? `worst ${signed(s.worstDay.net)} on ${shortDay(s.worstDay.day)}` : '', toneClass(s.bestDay?.net ?? 0)),
            tile('To review', String(s.toReview), s.toReview ? 'trades not reviewed yet' : 'every trade reviewed', s.toReview ? 'zj-accent' : '', undefined, () => ctx.openTrade(null, true)),
        );
        daily.setData(days.sort(([a], [b]) => a.localeCompare(b)).slice(-30).map(([day, d]) => ({ label: day, value: d.net, tone: tone(d.net) })));
        hourly.setData(breakdown(trades, 'hour').map((r) => ({ label: r.key, value: r.net, tone: tone(r.net) })));
        activity.update(trades);
    };

    const renderToday = (): void => {
        // The plan box may hold what is being typed: refill it only while it has no focus.
        if (!plan.el.contains(document.activeElement)) plan.setValue(store.data.days[dayKey(Date.now())]?.plan ?? '');
        const all = ctx.trades();
        const rules = store.data.accounts[ctx.account()]?.rules;
        const p = ruleProgress(rules ?? { startBalance: 0, profitTarget: 0, maxLoss: 0, dailyLoss: 0 }, all);
        const limit = rules?.maxTrades ?? 0;
        todayBody.replaceChildren(
            el('div', 'zj-today', el('span', '', limit ? `${p.todayTrades} of ${limit} trades` : `${p.todayTrades} trade${p.todayTrades === 1 ? '' : 's'}`), el('span', toneClass(p.todayNet), signed(p.todayNet))),
            ...(limit
                ? [meter(p.todayTrades / limit, p.todayTrades >= limit ? 'loss' : 'accent'), el('div', 'zj-hint', p.todayTrades >= limit ? 'Daily trade limit reached.' : `${limit - p.todayTrades} trade${limit - p.todayTrades === 1 ? '' : 's'} left today`)]
                : [el('div', 'zj-hint', 'Set a daily trade limit under Account.')]),
        );
        const recent = all.slice(0, 5);
        recentList.replaceChildren(
            ...recent.map((t) => {
                const row = el('button', { type: 'button' }, el('b', '', `${t.symbol} · ${sideLabel(t).toLowerCase()}`), el('span', toneClass(t.net), signed(t.net)), el('small', '', `${shortDay(dayKey(t.closedAt))} · ${clock(t.closedAt)}`));
                row.addEventListener('click', () => ctx.openTrade(t.key));
                return row;
            }),
        );
        if (!recent.length) recentList.replaceChildren(el('div', 'zj-hint', 'No trades yet.'));
        if (!editing || editing !== ctx.account()) {
            editing = '';
            renderAccount();
        }
    };

    const renderAccount = (): void => {
        const account = store.data.accounts[ctx.account()];
        rulesButton.el.hidden = !account;
        if (!account) return accountBody.replaceChildren(el('div', 'zj-hint', 'No account yet.'));
        const rules = account.rules;
        rulesButton.setText(rules ? 'Edit' : 'Set rules');
        const name = el('div', 'zj-today', el('span', '', account.alias ?? String(account.login)), el('span', 'zj-sub', account.currency));
        if (!rules) return accountBody.replaceChildren(name, el('div', 'zj-hint', `${account.server}. Set a challenge's limits to track its target, maximum loss and daily loss.`));
        const p = ruleProgress(rules, ctx.trades());
        const room = rules.maxLoss - Math.max(0, -p.profit);
        const dayRoom = rules.dailyLoss - Math.max(0, -p.todayNet);
        accountBody.replaceChildren(
            name,
            el('div', 'zj-row', el('span', '', 'Balance'), el('b', '', money(rules.startBalance + p.profit))),
            el('div', 'zj-row', el('span', '', 'Room to max loss'), el('b', room <= 0 ? 'zj-loss' : '', money(room))),
            meter(1 - p.maxLoss, p.maxLoss >= 0.8 ? 'loss' : 'accent'),
            el('div', 'zj-row', el('span', '', "Today's loss limit"), el('b', dayRoom <= 0 ? 'zj-loss' : '', `${money(dayRoom)} left`)),
            meter(1 - p.dailyLoss, p.dailyLoss >= 0.8 ? 'loss' : 'accent'),
            el('div', 'zj-row', el('span', '', 'Target'), el('b', toneClass(p.profit), `${signed(p.profit)} / ${money(rules.profitTarget)}`)),
            meter(p.target, 'profit'),
        );
    };

    const editRules = (): void => {
        const account = store.data.accounts[ctx.account()];
        if (!account) return;
        editing = ctx.account();
        const current = account.rules;
        const fields: Array<[keyof PropRules, string]> = [
            ['startBalance', 'Starting balance'],
            ['profitTarget', 'Profit target'],
            ['maxLoss', 'Max loss'],
            ['dailyLoss', 'Daily loss'],
            ['maxTrades', 'Trades per day'],
        ];
        // An empty field reads 0: no limit.
        const inputs = fields.map(([key, name]) => ({ key, name, input: createNumberInput({ value: current?.[key] ?? 0, min: 0, emptyValue: 0, steppers: false, integer: key === 'maxTrades' }) }));
        const key = ctx.account();
        const done = (change: (rules: PropRules | undefined) => PropRules | undefined): void => {
            editing = '';
            store.update((d) => {
                const a = d.accounts[key];
                if (!a) return;
                const next = change(a.rules);
                if (next) a.rules = next;
                else delete a.rules;
            });
            renderAccount();
        };
        const save = createButton({ text: 'Save', size: 'sm', onClick: () => done(() => Object.fromEntries(inputs.map(({ key, input }) => [key, input.value])) as unknown as PropRules) });
        const cancel = createButton({ text: 'Cancel', variant: 'ghost', size: 'sm', onClick: () => done((r) => r) });
        const remove = createButton({ text: 'Remove', variant: 'ghost', size: 'sm', onClick: () => done(() => undefined) });
        accountBody.replaceChildren(el('div', 'zj-form', ...inputs.map(({ name, input }) => el('label', 'zj-field', name, input.el))), el('div', 'zj-actions', save.el, cancel.el, ...(current ? [remove.el] : [])));
    };

    return {
        el: page,
        render() {
            renderFigures();
            renderToday();
        },
        destroy() {
            equity.destroy();
            daily.destroy();
            hourly.destroy();
        },
    };
}
