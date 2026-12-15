import type { Mt5OrderRequest, Mt5OrderType, Mt5PendingOrder, Mt5Position, Mt5Snapshot, Mt5SymbolSpec, Mt5TradeResult } from '../../src/data/providers/mt5';
import type { OHLCV } from '../../src/core/model/ohlcv';

// A demo account that trades on replayed bars: market and pending orders fill, and stops and
// targets trigger, as the bars pass through their prices. Bars carry bid prices; a buy fills at
// the ask, the bid plus the symbol's spread.

/** What filling and valuing orders on one symbol needs; the spread is in price units. */
export type PaperSpec = Pick<Mt5SymbolSpec, 'symbol' | 'digits' | 'tickSize' | 'tickValueProfit' | 'tickValueLoss' | 'volumeMin' | 'volumeMax' | 'volumeStep' | 'currencyProfit'> & { spread: number };

export interface PaperOptions {
    /** Starting balance, in US dollars. */
    balance: number;
    /** Apply the prop firm rules: daily and overall loss limits, and the conduct checks. */
    prop: boolean;
    /** Account leverage (default 100, 1:100). */
    leverage?: number;
    /** Price units a market fill, a close and a stop loss fill worse than their price (default 0). */
    slippage?: number;
    /** The commission of one fill; a position pays it for its entry and its exit when it closes. */
    commission?: (fill: { symbol: string; volume: number; price: number }) => number;
}

export type ExitReason = 'close' | 'sl' | 'tp' | 'limit';

export interface ClosedTrade {
    ticket: number;
    symbol: string;
    side: 'buy' | 'sell';
    volume: number;
    entry: number;
    exit: number;
    sl: number;
    tp: number;
    openTime: number;
    closeTime: number;
    /** Net of {@link commission}. */
    profit: number;
    /** Commission paid on the entry and the exit (absent when none). */
    commission?: number;
    /** Maximum favorable unrealized excursion while the trade was open (account currency, >= 0). */
    mfe?: number;
    /** Maximum adverse unrealized excursion while the trade was open (account currency, <= 0). */
    mae?: number;
    /** Number of bars elapsed while the position was held (>= 1). */
    bars?: number;
    reason: ExitReason;
    digits: number;
}

export interface PaperStats {
    trades: number;
    wins: number;
    losses: number;
    /** Percent of closed trades that made money; null before the first. */
    winRate: number | null;
    /** Gross profit over gross loss; null without a losing trade. */
    profitFactor: number | null;
    /** Average result per closed trade. */
    expectancy: number | null;
    averageWin: number | null;
    averageLoss: number | null;
    netProfit: number;
    /** Largest fall of the closed-trade balance from its peak, in money and percent of that peak. */
    maxDrawdown: number;
    maxDrawdownPct: number;
}

export interface PropStatus {
    /** The day's equity floor: 5% under the higher of the balance and equity at the last day's end. */
    dailyFloor: number;
    /** The fixed floor 10% under the starting balance. */
    overallFloor: number;
    /** Why the account was closed, once a limit is reached. */
    terminated: string | null;
    warnings: Array<{ time: number; text: string }>;
}

/** Cached formatter: constructing an Intl.DateTimeFormat with an ICU time zone per bar stalls backtests. */
const SERVER_DAY_FMT = new Intl.DateTimeFormat('en-CA', { timeZone: 'America/New_York', year: 'numeric', month: '2-digit', day: '2-digit' });
const EMPTY_OPENED: ReadonlySet<number> = new Set();

/** Where the prop firm's day turns: 00:00 server time, which is 17:00 in New York on brokers that
 *  follow US daylight saving. */
export function serverDay(time: number): string {
    return SERVER_DAY_FMT.format(time + 7 * 3_600_000);
}

const DAILY_LOSS = 0.05;
const OVERALL_LOSS = 0.1;
const SHORT_HOLD_MS = 60_000;
const BURST_WINDOW_MS = 60_000;
const BURST_LIMIT = 5;
const LOT_SPIKE = 3;
const MARGIN_SHARE = 0.5;
/** Tickets far above a live terminal's, so a demo ticket never matches a real one. */
const FIRST_TICKET = 900_000_001;

interface Quote {
    bid: number;
    ask: number;
    /** The newest bar's open time and range, so an update to that bar only adds what is new. */
    bar: OHLCV;
}

const upperKeys = new Map<string, string>();
/** A symbol's upper-case key, remembered: upper-casing allocates a string, and it runs per bar per position. */
const keyOf = (symbol: string): string => {
    let key = upperKeys.get(symbol);
    if (key === undefined) upperKeys.set(symbol, (key = symbol.toUpperCase()));
    return key;
};

/** `Number(v.toFixed(digits))` without the string: it runs on every bar of every backtest. */
export const round = (v: number, digits: number): number => {
    const f = 10 ** digits;
    const x = Math.abs(v) * f;
    // A product within float error of a half can round either way, so the decimal rounding settles it.
    if (!(x < 1e15) || Math.abs(x - Math.floor(x) - 0.5) <= x * 1e-15 + 1e-12) return Number(v.toFixed(digits));
    const r = Math.round(x) / f;
    return v < 0 ? -r : r;
};

export class PaperAccount {
    readonly startBalance: number;
    readonly prop: boolean;
    readonly leverage: number;
    private readonly slip: number;
    private readonly fee: PaperOptions['commission'];
    balance: number;
    positions: Mt5Position[] = [];
    orders: Mt5PendingOrder[] = [];
    history: ClosedTrade[] = [];
    /** Replay time of the newest bar processed (epoch ms). */
    time = 0;
    private readonly specs = new Map<string, PaperSpec>();
    private readonly quotes = new Map<string, Quote>();
    private readonly barCounts = new Map<string, number>();
    private readonly openTrack = new Map<number, { mfe: number; mae: number; openBar: number }>();
    private nextTicket = FIRST_TICKET;
    private day = '';
    private dayRef: number;
    private terminated: string | null = null;
    private readonly warnings: PropStatus['warnings'] = [];
    private readonly actions: number[] = [];

    constructor(opts: PaperOptions) {
        this.startBalance = this.balance = this.dayRef = opts.balance;
        this.prop = opts.prop;
        this.leverage = opts.leverage ?? 100;
        this.slip = opts.slippage ?? 0;
        this.fee = opts.commission;
    }

    setSpec(spec: PaperSpec): void {
        this.specs.set(keyOf(spec.symbol), spec);
    }

    specOf(symbol: string): PaperSpec | undefined {
        return this.specs.get(keyOf(symbol));
    }

    quote(symbol: string): { bid: number; ask: number } | undefined {
        const q = this.quotes.get(keyOf(symbol));
        // The spread known now: a price can arrive before the symbol's details do.
        return q && { bid: q.bid, ask: q.bid + (this.specOf(symbol)?.spread ?? 0) };
    }

    /** Open time of the newest bar of `symbol` the account has seen; null before the first. */
    lastBarTime(symbol: string): number | null {
        return this.quotes.get(keyOf(symbol))?.bar.time ?? null;
    }

    /** The open positions valued at the latest quotes, plus the balance. */
    equity(): number {
        return this.balance + this.positions.reduce((sum, p) => sum + p.profit, 0);
    }

    /** Margin the open positions hold at the account's leverage. */
    margin(): number {
        return this.positions.reduce((sum, p) => sum + this.marginOf(p.symbol, p.volume, p.price), 0);
    }

    get tradeBlocked(): string {
        return this.terminated ?? '';
    }

    propStatus(): PropStatus {
        return { dailyFloor: this.dayRef * (1 - DAILY_LOSS), overallFloor: this.startBalance * (1 - OVERALL_LOSS), terminated: this.terminated, warnings: [...this.warnings] };
    }

    /** A replayed bar of `symbol`: a new one, or an update to the newest one (a tick), whose high
     *  and low cover the whole bar so far. Fills pending orders, then closes positions at their
     *  stop or target, then revalues everything at the close. */
    bar(symbol: string, bar: OHLCV): void {
        const key = keyOf(symbol);
        const spec = this.specs.get(key);
        const prev = this.quotes.get(key);
        if (prev && bar.time < prev.bar.time) return; // time only moves forward
        // An update to the bar already seen adds only the prices traded since: from its last
        // close to the new close, and any new extreme.
        const fresh = !prev || bar.time > prev.bar.time;
        if (fresh) this.barCounts.set(key, (this.barCounts.get(key) ?? 0) + 1);
        const span: OHLCV = fresh
            ? bar
            : {
                  ...bar,
                  open: prev.bar.close,
                  high: bar.high > prev.bar.high ? bar.high : Math.max(prev.bar.close, bar.close),
                  low: bar.low < prev.bar.low ? bar.low : Math.min(prev.bar.close, bar.close),
              };
        const spread = spec?.spread ?? 0;
        if (prev) {
            prev.bid = bar.close;
            prev.ask = bar.close + spread;
            prev.bar.time = bar.time;
            prev.bar.open = bar.open;
            prev.bar.high = bar.high;
            prev.bar.low = bar.low;
            prev.bar.close = bar.close;
            prev.bar.volume = bar.volume;
        } else {
            this.quotes.set(key, { bid: bar.close, ask: bar.close + spread, bar: { ...bar } });
        }
        const advanced = bar.time > this.time;
        if (advanced) this.time = bar.time;
        if (this.prop && (advanced || !this.day)) this.rollDay();
        if (!spec || this.terminated) {
            this.revalue();
            return;
        }
        const opened = this.orders.length ? this.fillOrders(key, span, spread) : EMPTY_OPENED;
        if (this.positions.length) this.trackExcursions(key, span, spread, opened);
        if (this.positions.length) this.exitPositions(key, span, spread, opened);
        if (this.positions.length) this.revalue();
        if (this.prop) this.checkLimits(key, span, spread);
    }

    place(req: Mt5OrderRequest): Mt5TradeResult {
        const spec = this.requireSpec(req.symbol);
        const quote = this.quote(req.symbol);
        if (!quote) throw new Error(`No replay price for ${req.symbol} yet.`);
        if (!(req.volume > 0)) throw new Error('The volume must be above zero.');
        const market = req.type === 'buy' || req.type === 'sell';
        const side = req.type.startsWith('buy') ? 'buy' : 'sell';
        const price = market ? (side === 'buy' ? quote.ask + this.slip : quote.bid - this.slip) : (req.price ?? 0);
        if (!(price > 0)) throw new Error('A pending order needs a price.');
        this.checkStops(side, price, req.sl ?? 0, req.tp ?? 0);
        if (!market) this.checkPendingSide(req.type, price, quote);
        if (market) this.checkMargin(req.symbol, req.volume, price);
        this.conduct('place', req);
        const ticket = this.nextTicket++;
        if (market) {
            this.open({ ticket, symbol: spec.symbol, side, volume: req.volume, price, sl: req.sl ?? 0, tp: req.tp ?? 0 });
            this.revalue();
            return { retcode: 10009, order: ticket, deal: ticket, price, volume: req.volume };
        }
        this.orders.push({ ticket, symbol: spec.symbol, digits: spec.digits, type: req.type, volume: req.volume, price, sl: req.sl ?? 0, tp: req.tp ?? 0, time: this.time, magic: 0, comment: req.comment ?? '' });
        this.bracketCheck(spec.symbol);
        return { retcode: 10009, order: ticket, deal: 0, price, volume: req.volume };
    }

    closePosition(ticket: number): Mt5TradeResult {
        this.notTerminated();
        const p = this.positions.find((x) => x.ticket === ticket);
        if (!p) throw new Error(`Position #${ticket} is not open.`);
        const q = this.quote(p.symbol)!;
        const price = p.side === 'buy' ? q.bid - this.slip : q.ask + this.slip;
        this.conduct('close');
        this.exit(p, price, 'close');
        this.revalue();
        return { retcode: 10009, order: ticket, deal: ticket, price, volume: p.volume };
    }

    cancelOrder(ticket: number): Mt5TradeResult {
        this.notTerminated();
        const o = this.orders.find((x) => x.ticket === ticket);
        if (!o) throw new Error(`Order #${ticket} is not pending.`);
        this.conduct('cancel');
        this.orders = this.orders.filter((x) => x !== o);
        return { retcode: 10009, order: ticket, deal: 0, price: o.price, volume: o.volume };
    }

    modifyPosition(ticket: number, sl: number, tp: number): Mt5TradeResult {
        this.notTerminated();
        const p = this.positions.find((x) => x.ticket === ticket);
        if (!p) throw new Error(`Position #${ticket} is not open.`);
        const q = this.quote(p.symbol)!;
        this.checkStops(p.side, p.side === 'buy' ? q.bid : q.ask, sl, tp);
        this.conduct('modify');
        p.sl = sl;
        p.tp = tp;
        return { retcode: 10009, order: ticket, deal: 0, price: p.price, volume: p.volume };
    }

    modifyOrder(ticket: number, price: number, sl: number, tp: number): Mt5TradeResult {
        this.notTerminated();
        const o = this.orders.find((x) => x.ticket === ticket);
        if (!o) throw new Error(`Order #${ticket} is not pending.`);
        const side = o.type.startsWith('buy') ? 'buy' : 'sell';
        this.checkStops(side, price, sl, tp);
        this.conduct('modify');
        Object.assign(o, { price, sl, tp });
        return { retcode: 10009, order: ticket, deal: 0, price, volume: o.volume };
    }

    snapshot(): Mt5Snapshot {
        const equity = this.equity();
        const margin = this.margin();
        return {
            account: {
                login: 0,
                server: 'Replay',
                currency: 'USD',
                mode: 'demo',
                balance: this.balance,
                equity,
                margin,
                freeMargin: equity - margin,
                profit: equity - this.balance,
                leverage: this.leverage,
                tradeAllowed: !this.terminated,
                tradeBlocked: this.terminated ?? '',
            },
            positions: this.positions.map((p) => ({ ...p })),
            orders: this.orders.map((o) => ({ ...o })),
        };
    }

    stats(): PaperStats {
        const results = this.history.map((t) => t.profit);
        const wins = results.filter((r) => r > 0);
        const losses = results.filter((r) => r < 0);
        const sum = (xs: number[]): number => xs.reduce((a, b) => a + b, 0);
        const grossWin = sum(wins);
        const grossLoss = -sum(losses);
        let peak = this.startBalance;
        let running = this.startBalance;
        let maxDrawdown = 0;
        let maxDrawdownPct = 0;
        for (const r of results) {
            running += r;
            peak = Math.max(peak, running);
            if (peak - running > maxDrawdown) {
                maxDrawdown = peak - running;
                maxDrawdownPct = ((peak - running) / peak) * 100;
            }
        }
        return {
            trades: results.length,
            wins: wins.length,
            losses: losses.length,
            winRate: results.length ? (wins.length / results.length) * 100 : null,
            profitFactor: grossLoss > 0 ? grossWin / grossLoss : null,
            expectancy: results.length ? sum(results) / results.length : null,
            averageWin: wins.length ? grossWin / wins.length : null,
            averageLoss: losses.length ? -grossLoss / losses.length : null,
            netProfit: this.balance - this.startBalance,
            maxDrawdown,
            maxDrawdownPct,
        };
    }

    // ── internals ──

    private requireSpec(symbol: string): PaperSpec {
        this.notTerminated();
        const spec = this.specOf(symbol);
        if (!spec) throw new Error(`The details of ${symbol} are not loaded yet. Connect MetaTrader 5 to trade it in replay.`);
        return spec;
    }

    private notTerminated(): void {
        if (this.terminated) throw new Error(`The account is closed: ${this.terminated}`);
    }

    private checkStops(side: 'buy' | 'sell', price: number, sl: number, tp: number): void {
        const up = side === 'buy' ? 1 : -1;
        if (sl > 0 && (sl - price) * up >= 0) throw new Error(`The stop loss must sit ${side === 'buy' ? 'below' : 'above'} the entry.`);
        if (tp > 0 && (tp - price) * up <= 0) throw new Error(`The take profit must sit ${side === 'buy' ? 'above' : 'below'} the entry.`);
    }

    private checkPendingSide(type: Mt5OrderType, price: number, q: { bid: number; ask: number }): void {
        const ok = type === 'buy_limit' ? price < q.ask : type === 'buy_stop' ? price > q.ask : type === 'sell_limit' ? price > q.bid : price < q.bid;
        if (!ok) throw new Error(`A ${type.replace('_', ' ')} at ${price} would fill at once; send a market order instead.`);
    }

    private marginOf(symbol: string, volume: number, price: number): number {
        const spec = this.specOf(symbol);
        if (!spec || !(spec.tickSize > 0)) return 0;
        // The position's worth in the account currency, at the tick value of the moment.
        return ((price / spec.tickSize) * spec.tickValueProfit * volume) / this.leverage;
    }

    /** Why a market order of `volume` at `price` would be refused for margin, or '' when it fits. */
    marginRefusal(symbol: string, volume: number, price: number): string {
        const need = this.marginOf(symbol, volume, price);
        const free = this.equity() - this.margin();
        return need > free ? `Not enough free margin: ${need.toFixed(2)} USD needed at 1:${this.leverage}, ${free.toFixed(2)} USD free.` : '';
    }

    private checkMargin(symbol: string, volume: number, price: number): void {
        const refusal = this.marginRefusal(symbol, volume, price);
        if (refusal) throw new Error(refusal);
        const need = this.marginOf(symbol, volume, price);
        if (this.prop && this.margin() + need > MARGIN_SHARE * this.equity()) this.warn(`Overleveraging: the open positions hold more than ${MARGIN_SHARE * 100}% of the equity as margin.`);
    }

    private open(p: Pick<Mt5Position, 'ticket' | 'symbol' | 'side' | 'volume' | 'price' | 'sl' | 'tp'>): void {
        const spec = this.specOf(p.symbol)!;
        this.positions.push({ ...p, digits: spec.digits, current: p.price, profit: 0, swap: 0, time: this.time, magic: 0, comment: '' });
        this.openTrack.set(p.ticket, { mfe: 0, mae: 0, openBar: this.barCounts.get(keyOf(p.symbol)) ?? 0 });
    }

    private trackExcursions(key: string, bar: OHLCV, spread: number, opened: ReadonlySet<number>): void {
        for (const p of this.positions) {
            if (keyOf(p.symbol) !== key) continue;
            const tr = this.openTrack.get(p.ticket);
            if (!tr) continue;
            const low = p.side === 'buy' ? bar.low : bar.low + spread;
            const high = p.side === 'buy' ? bar.high : bar.high + spread;
            // Clamp excursions to stop/target when this bar hits them so MFE/MAE never look past the exit.
            const effLow = p.side === 'buy' ? (p.sl > 0 && low < p.sl ? p.sl : low) : p.tp > 0 && low < p.tp ? p.tp : low;
            const effHigh = p.side === 'buy' ? (p.tp > 0 && high > p.tp ? p.tp : high) : p.sl > 0 && high > p.sl ? p.sl : high;
            const favPrice = p.side === 'buy' ? (opened.has(p.ticket) ? Math.max(p.price, effHigh) : effHigh) : opened.has(p.ticket) ? Math.min(p.price, effLow) : effLow;
            const advPrice = p.side === 'buy' ? (opened.has(p.ticket) ? Math.min(p.price, effLow) : effLow) : opened.has(p.ticket) ? Math.max(p.price, effHigh) : effHigh;
            const fav = this.profitAt(p, favPrice);
            const adv = this.profitAt(p, advPrice);
            if (fav > tr.mfe) tr.mfe = fav;
            if (adv < tr.mae) tr.mae = adv;
        }
    }

    private profitAt(p: Mt5Position, price: number): number {
        const spec = this.specOf(p.symbol);
        if (!spec || !(spec.tickSize > 0)) return 0;
        const move = (p.side === 'buy' ? price - p.price : p.price - price) / spec.tickSize;
        return move * (move >= 0 ? spec.tickValueProfit : spec.tickValueLoss) * p.volume;
    }

    private exit(p: Mt5Position, price: number, reason: ExitReason): void {
        const commission = this.fee ? this.fee({ symbol: p.symbol, volume: p.volume, price: p.price }) + this.fee({ symbol: p.symbol, volume: p.volume, price }) : 0;
        const rawProfit = this.profitAt(p, price);
        const profit = round(rawProfit - commission, 2);
        this.balance = round(this.balance + profit, 2);
        this.positions = this.positions.filter((x) => x !== p);
        const tr = this.openTrack.get(p.ticket);
        this.openTrack.delete(p.ticket);
        const mfe = round(Math.max(tr?.mfe ?? 0, rawProfit, 0), 2);
        const mae = round(Math.min(tr?.mae ?? 0, rawProfit, 0), 2);
        const curBars = this.barCounts.get(keyOf(p.symbol)) ?? 0;
        const bars = Math.max(1, curBars - (tr?.openBar ?? curBars));
        this.history.push({ ticket: p.ticket, symbol: p.symbol, side: p.side, volume: p.volume, entry: p.price, exit: price, sl: p.sl, tp: p.tp, openTime: p.time, closeTime: this.time, profit, ...(commission ? { commission: round(commission, 2) } : {}), mfe, mae, bars, reason, digits: p.digits });
        if (this.prop && reason !== 'limit' && this.time - p.time < SHORT_HOLD_MS) this.warn(`Tick scalping: #${p.ticket} was held under a minute.`);
    }

    /** Fills the pending orders the bar reaches; returns the tickets it opened. */
    private fillOrders(key: string, bar: OHLCV, spread: number): Set<number> {
        const opened = new Set<number>();
        for (const o of [...this.orders]) {
            if (keyOf(o.symbol) !== key) continue;
            const askHigh = bar.high + spread;
            const askLow = bar.low + spread;
            let fill: number | null = null;
            if (o.type === 'buy_limit' && askLow <= o.price) fill = Math.min(o.price, bar.open + spread);
            else if (o.type === 'buy_stop' && askHigh >= o.price) fill = Math.max(o.price, bar.open + spread);
            else if (o.type === 'sell_limit' && bar.high >= o.price) fill = Math.max(o.price, bar.open);
            else if (o.type === 'sell_stop' && bar.low <= o.price) fill = Math.min(o.price, bar.open);
            if (fill == null) continue;
            this.orders = this.orders.filter((x) => x !== o);
            const side = o.type.startsWith('buy') ? 'buy' : 'sell';
            this.open({ ticket: o.ticket, symbol: o.symbol, side, volume: o.volume, price: fill, sl: o.sl, tp: o.tp });
            opened.add(o.ticket);
        }
        return opened;
    }

    /** A stop or target inside the bar's range closes the position there; with both inside, the
     *  stop is taken (the bar alone cannot say which came first). */
    private exitPositions(key: string, bar: OHLCV, spread: number, opened: ReadonlySet<number>): void {
        for (const p of [...this.positions]) {
            if (keyOf(p.symbol) !== key) continue;
            const low = p.side === 'buy' ? bar.low : bar.low + spread;
            const high = p.side === 'buy' ? bar.high : bar.high + spread;
            const barOpen = p.side === 'buy' ? bar.open : bar.open + spread;
            // A position this bar opened was not there at the bar's open: it can only gap from its entry.
            const open = opened.has(p.ticket) ? (p.side === 'buy' ? p.price - spread : p.price + spread) : barOpen;
            const slHit = p.sl > 0 && (p.side === 'buy' ? low <= p.sl : high >= p.sl);
            const tpHit = p.tp > 0 && (p.side === 'buy' ? high >= p.tp : low <= p.tp);
            if (slHit) this.exit(p, p.side === 'buy' ? Math.min(p.sl, open) - this.slip : Math.max(p.sl, open) + this.slip, 'sl');
            else if (tpHit) this.exit(p, p.side === 'buy' ? Math.max(p.tp, open) : Math.min(p.tp, open), 'tp');
        }
    }

    private revalue(): void {
        if (!this.positions.length) return;
        for (const p of this.positions) {
            const key = keyOf(p.symbol);
            const q = this.quotes.get(key);
            if (!q) continue;
            const spread = this.specs.get(key)?.spread ?? 0;
            p.current = p.side === 'buy' ? q.bid : q.bid + spread;
            p.profit = round(this.profitAt(p, p.current), 2);
        }
    }

    private rollDay(): void {
        const day = serverDay(this.time);
        if (day === this.day) return;
        // The day's limit counts from the higher of the balance and equity at the day's end.
        if (this.day) this.dayRef = Math.max(this.balance, this.equity());
        this.day = day;
    }

    /** Floating losses count: the equity is held against both floors at the bar's low and at its
     *  high, every position on `key` valued at the same price (a hedge loses at one end only).
     *  Reaching a floor closes the account there. */
    private checkLimits(key: string, bar: OHLCV, spread: number): void {
        const exitAt = (p: Mt5Position, bid: number): number => (keyOf(p.symbol) !== key ? p.current : p.side === 'buy' ? bid : bid + spread);
        const equityAt = (bid: number): number => this.balance + this.positions.reduce((sum, p) => sum + (keyOf(p.symbol) === key ? this.profitAt(p, exitAt(p, bid)) : p.profit), 0);
        const [low, high] = [equityAt(bar.low), equityAt(bar.high)];
        const worstBid = low <= high ? bar.low : bar.high;
        const worst = Math.min(low, high);
        const { dailyFloor, overallFloor } = this.propStatus();
        const hit = worst <= overallFloor ? `the maximum overall loss (${OVERALL_LOSS * 100}%) was reached` : worst <= dailyFloor ? `the maximum daily loss (${DAILY_LOSS * 100}%) was reached` : null;
        if (!hit) return;
        for (const p of [...this.positions]) this.exit(p, exitAt(p, worstBid), 'limit');
        this.orders = [];
        this.terminated = hit;
        this.warnings.push({ time: this.time, text: `Account closed: ${hit}.` });
    }

    private warn(text: string): void {
        if (this.warnings.some((w) => w.text === text && this.time - w.time < BURST_WINDOW_MS)) return;
        this.warnings.push({ time: this.time, text });
    }

    /** The conduct checks a prop firm reviews: bursts of requests and lot sizes far from the usual. */
    private conduct(kind: 'place' | 'close' | 'cancel' | 'modify', req?: Mt5OrderRequest): void {
        if (!this.prop) return;
        this.actions.push(this.time);
        while (this.actions.length && this.time - this.actions[0]! > BURST_WINDOW_MS) this.actions.shift();
        if (this.actions.length > BURST_LIMIT) this.warn(`Request spam: more than ${BURST_LIMIT} orders, changes or closes within a minute.`);
        if (kind !== 'place' || !req) return;
        const lots = this.history.map((t) => t.volume).sort((a, b) => a - b);
        if (lots.length >= 3) {
            const median = lots[Math.floor(lots.length / 2)]!;
            if (req.volume > LOT_SPIKE * median) this.warn(`Unusual lot size: ${req.volume} lots against a usual ${median}.`);
        }
    }

    /** A buy stop and a sell stop waiting on one symbol at once is a news bracket. */
    private bracketCheck(symbol: string): void {
        if (!this.prop) return;
        const types = new Set(this.orders.filter((o) => o.symbol === symbol).map((o) => o.type));
        if (types.has('buy_stop') && types.has('sell_stop')) this.warn(`News bracketing: a buy stop and a sell stop wait on ${symbol} together.`);
    }
}
