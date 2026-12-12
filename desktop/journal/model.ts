// Zentra Journal's data and the figures it shows. MT5 deals are the record: trades are rebuilt
// from them every time, and only what the trader adds (notes, tags, levels, pictures) is kept
// beside them, keyed by the account and the MT5 position, which never change.

/** A deal as the Expert Advisor reports it. Times are epoch milliseconds. */
export interface JournalDeal {
    ticket: number;
    position: number;
    time: number;
    /** `buy` and `sell` are trades; `balance`, `credit` and the rest are cash movements. */
    type: string;
    entry: string;
    symbol: string;
    volume: number;
    price: number;
    sl: number;
    tp: number;
    commission: number;
    swap: number;
    fee: number;
    profit: number;
}

/** A picture the trader attached: its file in the journal's folder and its own name. */
export interface Shot {
    file: string;
    name: string;
}

/** The limits of a funded-account challenge, in the account's currency. */
export interface PropRules {
    startBalance: number;
    profitTarget: number;
    maxLoss: number;
    dailyLoss: number;
    /** Most trades to take in a day; 0 or absent: no limit. */
    maxTrades?: number;
}

export interface JournalAccount {
    login: number;
    server: string;
    currency: string;
    /** The trader's own name for the account. */
    alias?: string;
    rules?: PropRules;
    /** Every deal read so far, oldest first; kept so the account reads while another is logged in. */
    deals: JournalDeal[];
    /** When the deals were last read from the terminal. */
    syncedAt?: number;
}

export interface TradeNote {
    notes?: string;
    tags?: string[];
    /** The stop and target the trader set here; they win over the ones the opening deal carried. */
    sl?: number;
    tp?: number;
    shots?: Shot[];
    /** 1 to 5. */
    rating?: number;
    mistakes?: string[];
    /** The setup or playbook the trade followed. */
    setup?: string;
    reviewed?: boolean;
}

export interface DayNote {
    /** The session plan, written before trading. */
    plan?: string;
    note?: string;
    shots?: Shot[];
}

export interface JournalData {
    version: 1;
    /** By {@link accountKey}. */
    accounts: Record<string, JournalAccount>;
    /** By {@link tradeKey}. */
    trades: Record<string, TradeNote>;
    /** By local date, `YYYY-MM-DD`. */
    days: Record<string, DayNote>;
}

export interface JournalTrade {
    key: string;
    account: string;
    position: number;
    symbol: string;
    direction: 'long' | 'short';
    openedAt: number;
    closedAt: number;
    volume: number;
    entry: number;
    exit: number;
    sl: number | null;
    tp: number | null;
    /** Profit plus commission, swap and fees, in the account's currency. */
    net: number;
    /** The move from entry to exit in units of the planned risk; null without a stop. */
    r: number | null;
    note: TradeNote;
    /** The position's deals, oldest first. */
    deals: JournalDeal[];
}

export const emptyJournal = (): JournalData => ({ version: 1, accounts: {}, trades: {}, days: {} });

export const accountKey = (login: number, server: string): string => `${login}@${server}`;
export const tradeKey = (account: string, position: number): string => `${account}#${position}`;

/** The local calendar day of a time, `YYYY-MM-DD`. */
export function dayKey(time: number): string {
    const d = new Date(time);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** `deals` merged into `known` by ticket, the newer copy winning, oldest first. */
export function mergeDeals(known: readonly JournalDeal[], deals: readonly JournalDeal[]): JournalDeal[] {
    const byTicket = new Map(known.map((d) => [d.ticket, d]));
    for (const d of deals) byTicket.set(d.ticket, d);
    return [...byTicket.values()].sort((a, b) => a.time - b.time || a.ticket - b.ticket);
}

const vwap = (deals: readonly JournalDeal[]): number => {
    const volume = deals.reduce((s, d) => s + d.volume, 0);
    return volume ? deals.reduce((s, d) => s + d.price * d.volume, 0) / volume : 0;
};

/**
 * The account's closed trades, newest first: one per MT5 position, so hedged positions on one
 * symbol stay apart. A position still open, or whose opening fell before the deals read, is left
 * out. A reversal (`inout`) deal counts as a close.
 */
export function accountTrades(data: JournalData, account: string): JournalTrade[] {
    const deals = data.accounts[account]?.deals ?? [];
    const groups = new Map<number, JournalDeal[]>();
    for (const d of deals) {
        if (d.type !== 'buy' && d.type !== 'sell') continue;
        let group = groups.get(d.position);
        if (!group) groups.set(d.position, (group = []));
        group.push(d);
    }
    const out: JournalTrade[] = [];
    for (const [position, group] of groups) {
        const ins = group.filter((d) => d.entry === 'in');
        const outs = group.filter((d) => d.entry !== 'in');
        if (!ins.length || !outs.length) continue;
        const volume = ins.reduce((s, d) => s + d.volume, 0);
        const closed = outs.reduce((s, d) => s + d.volume, 0);
        if (closed + 1e-9 < volume) continue;
        const key = tradeKey(account, position);
        const note = data.trades[key] ?? {};
        const direction = ins[0]!.type === 'buy' ? 'long' : 'short';
        const entry = vwap(ins);
        const exit = vwap(outs);
        const opening = ins[0]!;
        const sl = note.sl ?? (opening.sl > 0 ? opening.sl : null);
        const tp = note.tp ?? (opening.tp > 0 ? opening.tp : null);
        const risk = sl === null ? 0 : Math.abs(entry - sl);
        out.push({
            key,
            account,
            position,
            symbol: opening.symbol,
            direction,
            openedAt: opening.time,
            closedAt: outs[outs.length - 1]!.time,
            volume,
            entry,
            exit,
            sl,
            tp,
            net: group.reduce((s, d) => s + d.profit + d.commission + d.swap + d.fee, 0),
            r: risk > 0 ? ((direction === 'long' ? 1 : -1) * (exit - entry)) / risk : null,
            note,
            deals: group,
        });
    }
    return out.sort((a, b) => b.closedAt - a.closedAt);
}

export interface JournalStats {
    trades: number;
    wins: number;
    losses: number;
    /** Share of trades that made money, 0..1; null without trades. */
    winRate: number | null;
    net: number;
    /** Gross profit over gross loss; null without losses. */
    profitFactor: number | null;
    avgWin: number | null;
    avgLoss: number | null;
    /** Net per trade. */
    expectancy: number | null;
    avgR: number | null;
    /** The deepest fall of the running net P&L from its high, as a positive figure. */
    maxDrawdown: number;
    /** Share of trading days that ended up, 0..1; null without trades. */
    dayWinRate: number | null;
    bestDay: { day: string; net: number } | null;
    worstDay: { day: string; net: number } | null;
    /** Wins (positive) or losses (negative) in a row up to the latest trade; a flat trade ends a run. */
    streak: number;
    longestWinStreak: number;
    longestLossStreak: number;
    /** Mean time from the first entry to the last exit. */
    avgHoldMs: number | null;
    /** Trades not marked reviewed. */
    toReview: number;
}

export function journalStats(trades: readonly JournalTrade[]): JournalStats {
    const wins = trades.filter((t) => t.net > 0);
    const losses = trades.filter((t) => t.net < 0);
    const grossWin = wins.reduce((s, t) => s + t.net, 0);
    const grossLoss = -losses.reduce((s, t) => s + t.net, 0);
    const rs = trades.flatMap((t) => (t.r === null ? [] : [t.r]));
    let run = 0;
    let peak = 0;
    let maxDrawdown = 0;
    let streak = 0;
    let longestWinStreak = 0;
    let longestLossStreak = 0;
    for (const t of [...trades].sort((a, b) => a.closedAt - b.closedAt)) {
        run += t.net;
        peak = Math.max(peak, run);
        maxDrawdown = Math.max(maxDrawdown, peak - run);
        streak = t.net > 0 ? Math.max(streak, 0) + 1 : t.net < 0 ? Math.min(streak, 0) - 1 : 0;
        longestWinStreak = Math.max(longestWinStreak, streak);
        longestLossStreak = Math.max(longestLossStreak, -streak);
    }
    const days = [...dailySummary(trades)].map(([day, d]) => ({ day, net: d.net }));
    const byNet = [...days].sort((a, b) => b.net - a.net);
    const net = grossWin - grossLoss;
    return {
        trades: trades.length,
        wins: wins.length,
        losses: losses.length,
        winRate: trades.length ? wins.length / trades.length : null,
        net,
        profitFactor: grossLoss > 0 ? grossWin / grossLoss : null,
        avgWin: wins.length ? grossWin / wins.length : null,
        avgLoss: losses.length ? -grossLoss / losses.length : null,
        expectancy: trades.length ? net / trades.length : null,
        avgR: rs.length ? rs.reduce((s, r) => s + r, 0) / rs.length : null,
        maxDrawdown,
        dayWinRate: days.length ? days.filter((d) => d.net > 0).length / days.length : null,
        bestDay: byNet[0] ?? null,
        worstDay: byNet[byNet.length - 1] ?? null,
        streak,
        longestWinStreak,
        longestLossStreak,
        avgHoldMs: trades.length ? trades.reduce((s, t) => s + t.closedAt - t.openedAt, 0) / trades.length : null,
        toReview: trades.filter((t) => !t.note.reviewed).length,
    };
}

/** The running net P&L after each trade, oldest first. */
export function equityCurve(trades: readonly JournalTrade[]): Array<{ x: number; y: number }> {
    let run = 0;
    return [...trades].sort((a, b) => a.closedAt - b.closedAt).map((t) => ({ x: t.closedAt, y: (run += t.net) }));
}

export interface DaySummary {
    net: number;
    trades: number;
    wins: number;
}

/** Net P&L, trades and wins by the local day each trade closed. */
export function dailySummary(trades: readonly JournalTrade[]): Map<string, DaySummary> {
    const days = new Map<string, DaySummary>();
    for (const t of trades) {
        const key = dayKey(t.closedAt);
        const day = days.get(key) ?? { net: 0, trades: 0, wins: 0 };
        day.net += t.net;
        day.trades += 1;
        if (t.net > 0) day.wins += 1;
        days.set(key, day);
    }
    return days;
}

export type Dimension = 'symbol' | 'direction' | 'weekday' | 'hour' | 'hold' | 'tag' | 'mistake' | 'setup';

export interface BreakdownRow {
    key: string;
    trades: number;
    wins: number;
    net: number;
}

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const HOLDS: Array<[number, string]> = [
    [5 * 60_000, '< 5 min'],
    [30 * 60_000, '5–30 min'],
    [2 * 3_600_000, '30 min–2 h'],
    [8 * 3_600_000, '2–8 h'],
    [Infinity, '> 8 h'],
];

/** The keys a trade counts under: a trade with two tags counts under both, one without a setup under none. */
function keysOf(t: JournalTrade, by: Dimension): string[] {
    switch (by) {
        case 'symbol':
            return [t.symbol];
        case 'direction':
            return [t.direction === 'long' ? 'Long' : 'Short'];
        case 'weekday':
            return [WEEKDAYS[(new Date(t.openedAt).getDay() + 6) % 7]!];
        case 'hour':
            return [`${String(new Date(t.openedAt).getHours()).padStart(2, '0')}:00`];
        case 'hold':
            return [HOLDS.find(([limit]) => t.closedAt - t.openedAt < limit)![1]];
        case 'tag':
            return t.note.tags ?? [];
        case 'mistake':
            return t.note.mistakes ?? [];
        case 'setup':
            return t.note.setup ? [t.note.setup] : [];
    }
}

/** Trades, wins and net P&L grouped by one dimension. Weekdays, hours and holding times keep their own order; the rest run from the best net P&L down. */
export function breakdown(trades: readonly JournalTrade[], by: Dimension): BreakdownRow[] {
    const rows = new Map<string, BreakdownRow>();
    for (const t of trades) {
        for (const key of keysOf(t, by)) {
            const row = rows.get(key) ?? { key, trades: 0, wins: 0, net: 0 };
            row.trades += 1;
            row.net += t.net;
            if (t.net > 0) row.wins += 1;
            rows.set(key, row);
        }
    }
    const order = by === 'weekday' ? WEEKDAYS : by === 'hold' ? HOLDS.map(([, k]) => k) : null;
    const list = [...rows.values()];
    if (order) return list.sort((a, b) => order.indexOf(a.key) - order.indexOf(b.key));
    if (by === 'hour') return list.sort((a, b) => a.key.localeCompare(b.key));
    return list.sort((a, b) => b.net - a.net);
}

export interface RuleProgress {
    /** Net P&L since the start. */
    profit: number;
    /** Share of the profit target reached, 0..1. */
    target: number;
    /** Share of the maximum loss used, 0..1. */
    maxLoss: number;
    /** Share of the daily loss used today, 0..1. */
    dailyLoss: number;
    todayNet: number;
    todayTrades: number;
}

/** How far the account is along its challenge: the target it made, the losses it used. */
export function ruleProgress(rules: PropRules, trades: readonly JournalTrade[], now = Date.now()): RuleProgress {
    const profit = trades.reduce((s, t) => s + t.net, 0);
    const today = dayKey(now);
    const todays = trades.filter((t) => dayKey(t.closedAt) === today);
    const todayNet = todays.reduce((s, t) => s + t.net, 0);
    const share = (used: number, limit: number): number => (limit > 0 ? Math.min(1, Math.max(0, used / limit)) : 0);
    return {
        profit,
        target: share(profit, rules.profitTarget),
        maxLoss: share(-profit, rules.maxLoss),
        dailyLoss: share(-todayNet, rules.dailyLoss),
        todayNet,
        todayTrades: todays.length,
    };
}

/** What `journal_legacy` reads from the earlier journal's database. */
export interface LegacyDump {
    accounts: Array<{ id: string; name: string; alias: string | null; currency: string }>;
    executions: Array<{
        id: string;
        account_id: string;
        symbol: string;
        side: string;
        quantity: number;
        price: number;
        fee: number;
        executed_at: string;
        import_metadata_json: string | null;
    }>;
    trades: Array<{ key: string; account_id: string; execution_ids_json: string; notes: string | null; tags_json: string | null; stop_loss: number | null; profit_target: number | null }>;
    days: Array<{ date: string; note: string }>;
    settings: Array<{ key: string; value: string }>;
    shots: Array<{ ownerType: string; ownerId: string; name: string; file: string }>;
}

const parse = <T>(text: string | null | undefined): T | null => {
    try {
        return text ? (JSON.parse(text) as T) : null;
    } catch {
        return null;
    }
};

/** A picture's own name: the earlier journal kept `section|bias|timeframe|file name`. */
const shotName = (name: string): string => name.split('|').pop() || name;

/**
 * The earlier journal's MT5 accounts, trades, notes, pictures and challenge rules as a journal.
 * Its fills turn back into deals: the closing fill carries the profit MT5 reported, and the fee
 * becomes commission, so each trade's net P&L comes out as before. Accounts that did not come
 * from MT5 have no deals to rebuild and are left out.
 */
export function fromLegacy(dump: LegacyDump): JournalData {
    const data = emptyJournal();
    const keyOf = new Map<string, string>();
    for (const a of dump.accounts) {
        const m = /^MT5 (\d+) \S+ (.+)$/u.exec(a.name);
        if (!m) continue;
        const key = accountKey(Number(m[1]), m[2]!);
        keyOf.set(a.id, key);
        data.accounts[key] = { login: Number(m[1]), server: m[2]!, currency: a.currency, deals: [], ...(a.alias ? { alias: a.alias } : {}) };
    }
    const positionOf = new Map<string, number>();
    for (const x of dump.executions) {
        const account = keyOf.get(x.account_id);
        const meta = parse<{ id?: string; group?: string; reportedGrossPnl?: number }>(x.import_metadata_json);
        const position = Number(meta?.group?.replace(/^mt5:/, ''));
        if (!account || !meta || !Number.isFinite(position)) continue;
        positionOf.set(x.id, position);
        data.accounts[account]!.deals.push({
            ticket: Number(meta.id),
            position,
            time: Date.parse(x.executed_at),
            type: x.side,
            entry: meta.reportedGrossPnl === undefined ? 'in' : 'out',
            symbol: x.symbol,
            volume: x.quantity,
            price: x.price,
            sl: 0,
            tp: 0,
            commission: -x.fee,
            swap: 0,
            fee: 0,
            profit: meta.reportedGrossPnl ?? 0,
        });
    }
    for (const account of Object.values(data.accounts)) account.deals = mergeDeals([], account.deals);

    const noteKey = new Map<string, string>();
    for (const t of dump.trades) {
        const account = keyOf.get(t.account_id);
        const position = positionOf.get(parse<string[]>(t.execution_ids_json)?.[0] ?? '');
        if (!account || position === undefined) continue;
        const key = tradeKey(account, position);
        noteKey.set(t.key, key);
        const note: TradeNote = {};
        if (t.notes?.trim()) note.notes = t.notes;
        const tags = parse<string[]>(t.tags_json);
        if (tags?.length) note.tags = tags;
        if (t.stop_loss !== null) note.sl = t.stop_loss;
        if (t.profit_target !== null) note.tp = t.profit_target;
        if (Object.keys(note).length) data.trades[key] = note;
    }
    for (const d of dump.days) if (d.note.trim()) data.days[d.date] = { note: d.note };
    for (const s of dump.shots) {
        const shot = { file: s.file, name: shotName(s.name) };
        const owner = s.ownerType === 'day' ? (data.days[s.ownerId] ??= {}) : s.ownerType === 'trade' && noteKey.has(s.ownerId) ? (data.trades[noteKey.get(s.ownerId)!] ??= {}) : null;
        if (owner) (owner.shots ??= []).push(shot);
    }
    const rules = parse<Record<string, Partial<PropRules>>>(dump.settings.find((s) => s.key === 'accountRules')?.value);
    for (const [id, r] of Object.entries(rules ?? {})) {
        const account = data.accounts[keyOf.get(id) ?? ''];
        if (account && r.startBalance) account.rules = { startBalance: r.startBalance, profitTarget: r.profitTarget ?? 0, maxLoss: r.maxLoss ?? 0, dailyLoss: r.dailyLoss ?? 0 };
    }
    return data;
}
