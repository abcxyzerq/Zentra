import type { Mt5Provider } from './Mt5Provider';

/** Market orders (`buy`, `sell`) and the pending orders the terminal accepts. */
export type Mt5OrderType = 'buy' | 'sell' | 'buy_limit' | 'sell_limit' | 'buy_stop' | 'sell_stop';

export interface Mt5Account {
    login: number;
    server: string;
    currency: string;
    mode: 'demo' | 'contest' | 'real';
    balance: number;
    equity: number;
    margin: number;
    freeMargin: number;
    profit: number;
    leverage: number;
    /** The terminal, the Expert Advisor and the account all allow trading. */
    tradeAllowed: boolean;
    /** Why trading is blocked, when it is. */
    tradeBlocked: string;
}

export interface Mt5Position {
    ticket: number;
    symbol: string;
    /** Price decimals of the symbol. */
    digits: number;
    side: 'buy' | 'sell';
    volume: number;
    price: number;
    current: number;
    /** 0 = none. */
    sl: number;
    /** 0 = none. */
    tp: number;
    profit: number;
    swap: number;
    /** Open time, epoch ms UTC. */
    time: number;
    magic: number;
    comment: string;
}

export interface Mt5PendingOrder {
    ticket: number;
    symbol: string;
    digits: number;
    /** An {@link Mt5OrderType}, or a type Zentra does not place (`buy_stop_limit`, …). */
    type: string;
    volume: number;
    price: number;
    sl: number;
    tp: number;
    time: number;
    magic: number;
    comment: string;
}

/** What sizing and pricing an order on one symbol needs. Tick values are in the account currency, per lot. */
export interface Mt5SymbolSpec {
    symbol: string;
    digits: number;
    tickSize: number;
    tickValueLoss: number;
    tickValueProfit: number;
    volumeMin: number;
    volumeMax: number;
    volumeStep: number;
    /** The closest distance a stop or pending price may keep from the market, in price units. */
    stopsLevel: number;
    bid: number;
    ask: number;
    currencyProfit: string;
}

export interface Mt5Snapshot {
    account: Mt5Account;
    positions: Mt5Position[];
    orders: Mt5PendingOrder[];
    /** Present when the snapshot was asked for a symbol. */
    spec?: Mt5SymbolSpec;
}

export interface Mt5OrderRequest {
    symbol: string;
    type: Mt5OrderType;
    volume: number;
    /** Required for pending orders; ignored for market orders. */
    price?: number;
    sl?: number;
    tp?: number;
    comment?: string;
}

export interface Mt5TradeResult {
    retcode: number;
    order: number;
    deal: number;
    price: number;
    volume: number;
}

/**
 * Trading through the ZentraBridge Expert Advisor, over an {@link Mt5Provider}'s connection.
 * A rejected request throws an `Mt5Error` whose message is the terminal's reason. A
 * timed-out request may still have reached the broker: re-read the snapshot before retrying.
 *
 *   const trading = new Mt5Trading(provider);
 *   await trading.placeOrder({ symbol: 'EURUSD', type: 'buy', volume: 0.1, sl: 1.095 });
 */
export class Mt5Trading {
    constructor(private readonly provider: Mt5Provider) {}

    /** Account, open positions and pending orders, plus the symbol's spec when `symbol` is given. */
    snapshot(symbol?: string): Promise<Mt5Snapshot> {
        return this.provider.call<Mt5Snapshot>('snapshot', symbol ? { symbol } : {});
    }

    placeOrder(request: Mt5OrderRequest): Promise<Mt5TradeResult> {
        return this.provider.call<Mt5TradeResult>('order', { ...request });
    }

    closePosition(ticket: number): Promise<Mt5TradeResult> {
        return this.provider.call<Mt5TradeResult>('close', { ticket });
    }

    cancelOrder(ticket: number): Promise<Mt5TradeResult> {
        return this.provider.call<Mt5TradeResult>('cancel', { ticket });
    }

    /** Sets an open position's stop loss and take profit (0 removes one). */
    modifyPosition(ticket: number, sl: number, tp: number): Promise<Mt5TradeResult> {
        return this.provider.call<Mt5TradeResult>('modify', { ticket, sl, tp });
    }

    /** Moves a pending order's price, stop loss and take profit (0 removes a stop or target). */
    modifyOrder(ticket: number, price: number, sl: number, tp: number): Promise<Mt5TradeResult> {
        return this.provider.call<Mt5TradeResult>('modify', { ticket, price, sl, tp });
    }
}

/** The order that enters `side` at `entry`: market at the current price, else the pending type that waits for it. */
export function orderTypeFor(side: 'buy' | 'sell', entry: number | null, spec: Pick<Mt5SymbolSpec, 'bid' | 'ask'>): Mt5OrderType {
    if (entry == null || !(entry > 0)) return side;
    if (side === 'buy') return entry === spec.ask ? 'buy' : entry < spec.ask ? 'buy_limit' : 'buy_stop';
    return entry === spec.bid ? 'sell' : entry > spec.bid ? 'sell_limit' : 'sell_stop';
}

export type SizingMode = 'risk-percent' | 'risk-money' | 'lots';

export interface SizingInput {
    mode: SizingMode;
    /** Percent of balance, money in the account currency, or lots, by `mode`. */
    value: number;
    balance: number;
    entry: number;
    /** 0 = no stop loss. */
    stop: number;
    spec: Pick<Mt5SymbolSpec, 'tickSize' | 'tickValueLoss' | 'volumeMin' | 'volumeMax' | 'volumeStep'>;
}

export interface SizingResult {
    /** The volume to send; 0 when no valid size exists. */
    lots: number;
    /** Money lost at the stop for `lots`, in the account currency; null without a stop. */
    risk: number | null;
    /** Money lost at the stop per lot; null without a stop. */
    lossPerLot: number | null;
    /** `no-stop`: risk sizing needs a stop. `below-min`: the size rounds under the symbol's minimum.
     *  `above-max`: the size was cut to the symbol's maximum. */
    problem?: 'no-stop' | 'below-min' | 'above-max';
}

/** Money lost per lot between `entry` and `stop`, or null when either is missing. */
export function lossPerLot(entry: number, stop: number, spec: SizingInput['spec']): number | null {
    if (!(entry > 0) || !(stop > 0) || !(spec.tickSize > 0) || !(spec.tickValueLoss > 0)) return null;
    const ticks = Math.abs(entry - stop) / spec.tickSize;
    return ticks > 0 ? ticks * spec.tickValueLoss : null;
}

function stepDecimals(step: number): number {
    const text = String(step);
    const exp = /e-(\d+)$/.exec(text);
    if (exp) return Number(exp[1]);
    const dot = text.indexOf('.');
    return dot < 0 ? 0 : text.length - dot - 1;
}

/** Sizes a position by risk (percent of balance or a money amount) or by a fixed volume, rounded down to the volume step. */
export function positionSize(input: SizingInput): SizingResult {
    const { mode, value, balance, entry, stop, spec } = input;
    const perLot = lossPerLot(entry, stop, spec);
    let wanted: number;
    if (mode === 'lots') {
        wanted = value;
    } else {
        if (perLot == null) return { lots: 0, risk: null, lossPerLot: null, problem: 'no-stop' };
        wanted = (mode === 'risk-percent' ? (balance * value) / 100 : value) / perLot;
    }
    const step = spec.volumeStep > 0 ? spec.volumeStep : 0.01;
    let lots = Number((Math.floor(wanted / step + 1e-9) * step).toFixed(stepDecimals(step)));
    let problem: SizingResult['problem'];
    if (!(lots >= spec.volumeMin) || !(lots > 0)) {
        return { lots: 0, risk: null, lossPerLot: perLot, problem: 'below-min' };
    }
    if (lots > spec.volumeMax) {
        lots = spec.volumeMax;
        problem = 'above-max';
    }
    return { lots, risk: perLot == null ? null : lots * perLot, lossPerLot: perLot, ...(problem ? { problem } : {}) };
}
