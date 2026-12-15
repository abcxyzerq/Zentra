/**
 * A strategy's properties: the account and the costs its backtest assumes. They show on the
 * Properties tab of the strategy's settings, are saved with the strategy on the chart, and apply
 * to the backtest only: live trading sizes from the script and pays the account's real costs.
 */
import type { InputSchema, InputValue } from '../../src/plugin';
import type { PaperSpec } from '../replay/paper';

export type Sizing = 'lots' | 'equity' | 'risk';
export type CommissionType = 'lot' | 'percent' | 'order';

export interface StrategyProps {
    /** Starting balance. */
    capital: number;
    /** Lots, a percent of the equity, or the percent of the equity lost at the stop, per {@link sizing}. */
    size: number;
    sizing: Sizing;
    /** Positions the strategy may hold in one direction: a new signal adds one while fewer are open. */
    pyramiding: number;
    leverage: number;
    /** A fixed spread in points, or null for the symbol's own. */
    spread: number | null;
    /** Paid on the entry and again on the exit, per {@link commissionType}. */
    commission: number;
    commissionType: CommissionType;
    /** Points a market fill or a stop loss fills worse than its price. */
    slippage: number;
}

export const DEFAULT_PROPS: StrategyProps = { capital: 10_000, size: 0.1, sizing: 'lots', pyramiding: 1, leverage: 100, spread: null, commission: 0, commissionType: 'lot', slippage: 0 };

// Option values are saved with the chart: they stay as they are even if their labels change.
const SIZINGS: Record<string, Sizing> = { Lots: 'lots', '% of equity': 'equity', '% risk': 'risk' };
const COMMISSIONS: Record<string, CommissionType> = { 'Per lot': 'lot', Percent: 'percent', 'Per order': 'order' };
const SPREADS = ['Symbol', 'Fixed'];
const ACCOUNT = 'Account';
const COSTS = 'Costs';

/** The Properties tab of a strategy whose `strategy()` call sizes `volume` lots. */
export function strategyPropSchema(volume: number): InputSchema[] {
    return [
        { key: 'initial_capital', title: 'Initial capital', type: 'float', defval: DEFAULT_PROPS.capital, min: 1, step: 1000, group: ACCOUNT },
        { key: 'order_size', title: 'Order size', type: 'float', defval: volume, min: 0, step: 0.01, group: ACCOUNT, inline: 'size', tooltip: 'Used when the script gives target() no volume.' },
        { key: 'order_size_type', title: '', type: 'string', defval: 'Lots', options: Object.keys(SIZINGS), group: ACCOUNT, inline: 'size', tooltip: '% of equity uses that share of equity as margin at the account leverage. % risk sizes each position so its stop loss costs that share of equity.' },
        { key: 'pyramiding', title: 'Pyramiding', type: 'int', defval: 1, min: 1, max: 50, group: ACCOUNT, tooltip: 'Positions the strategy may hold in one direction. A new signal adds one while fewer are open.' },
        { key: 'leverage', title: 'Leverage, 1:', type: 'int', defval: DEFAULT_PROPS.leverage, min: 1, max: 5000, group: ACCOUNT },
        { key: 'spread_type', title: 'Spread', type: 'string', defval: 'Symbol', options: SPREADS, group: COSTS, inline: 'spread' },
        { key: 'spread', title: 'points', type: 'float', defval: 0, min: 0, step: 1, group: COSTS, inline: 'spread', tooltip: 'Used when the spread is Fixed.' },
        { key: 'commission', title: 'Commission', type: 'float', defval: 0, min: 0, step: 0.5, group: COSTS, inline: 'commission', tooltip: 'Paid on the entry and again on the exit.' },
        { key: 'commission_type', title: '', type: 'string', defval: 'Per lot', options: Object.keys(COMMISSIONS), group: COSTS, inline: 'commission' },
        { key: 'slippage', title: 'Slippage, points', type: 'float', defval: 0, min: 0, step: 1, group: COSTS, tooltip: 'Market entries, exits and stop losses fill this much worse. Take profits fill at their price.' },
    ];
}

const num = (v: InputValue | undefined, ok: (n: number) => boolean, fallback: number): number => (typeof v === 'number' && Number.isFinite(v) && ok(v) ? v : fallback);

/** The properties from their saved values, each one missing or out of range at its default. */
export function strategyProps(values: Readonly<Record<string, InputValue>>, volume: number): StrategyProps {
    const fixed = values.spread_type === 'Fixed';
    return {
        capital: num(values.initial_capital, (n) => n > 0, DEFAULT_PROPS.capital),
        size: num(values.order_size, (n) => n >= 0, volume),
        sizing: SIZINGS[String(values.order_size_type)] ?? 'lots',
        pyramiding: Math.floor(num(values.pyramiding, (n) => n >= 1, 1)),
        leverage: num(values.leverage, (n) => n >= 1, DEFAULT_PROPS.leverage),
        spread: fixed ? num(values.spread, (n) => n >= 0, 0) : null,
        commission: num(values.commission, (n) => n >= 0, 0),
        commissionType: COMMISSIONS[String(values.commission_type)] ?? 'lot',
        slippage: num(values.slippage, (n) => n >= 0, 0),
    };
}

/** The size of one point, the symbol's smallest quoted digit. */
export const pointOf = (spec: Pick<PaperSpec, 'digits'>): number => 10 ** -spec.digits;

/** What one lot at `price` is worth in the account currency. */
const lotWorth = (spec: PaperSpec, price: number): number => (spec.tickSize > 0 ? (price / spec.tickSize) * spec.tickValueProfit : 0);

/**
 * The lots of a new position entered at `entry` with its stop at `sl` (0 for none), rounded
 * down to the symbol's volume step. Throws when it cannot be sized or comes out under the
 * smallest volume the symbol takes.
 */
export function orderVolume(p: StrategyProps, spec: PaperSpec, equity: number, entry: number, sl: number): number {
    let lots = p.size;
    if (p.sizing === 'equity') {
        const worth = lotWorth(spec, entry);
        const marginPerLot = worth > 0 ? worth / Math.max(1, p.leverage) : 0;
        if (!(marginPerLot > 0)) throw new Error(`Cannot size ${spec.symbol} by % of equity at price ${entry}.`);
        lots = (equity * p.size) / 100 / marginPerLot;
    } else if (p.sizing === 'risk') {
        if (!(sl > 0)) throw new Error('% risk sizing needs a stop loss: give target() an sl.');
        const lossPerLot = spec.tickSize > 0 ? (Math.abs(entry - sl) / spec.tickSize) * spec.tickValueLoss : 0;
        if (!(lossPerLot > 0)) throw new Error('% risk sizing needs a stop loss away from the entry price.');
        lots = (equity * p.size) / 100 / lossPerLot;
    }
    const step = spec.volumeStep > 0 ? spec.volumeStep : 0.01;
    // The small epsilon keeps a whole number of steps from flooring one step short.
    const rounded = Math.min(spec.volumeMax || Infinity, Math.floor(lots / step + 1e-9) * step);
    const decimals = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
    const out = Number(rounded.toFixed(decimals));
    if (!(out >= spec.volumeMin) || !(out > 0)) throw new Error(`The order size comes to ${lots.toFixed(4)} lots, under the smallest ${spec.volumeMin} lots ${spec.symbol} takes.`);
    return out;
}

/** The commission of one fill of `volume` lots at `price`. */
export function commissionOf(p: StrategyProps, spec: PaperSpec, volume: number, price: number): number {
    if (!p.commission) return 0;
    if (p.commissionType === 'order') return p.commission;
    if (p.commissionType === 'percent') return (lotWorth(spec, price) * volume * p.commission) / 100;
    return p.commission * volume;
}

/** Saved property values, keyed as {@link strategyPropSchema} names them. */
export type PropValues = Record<string, InputValue>;

/**
 * The properties every strategy of a backtest runs with. Saves made before the properties were
 * shared kept one set for each strategy, in `legacy[id].props`; `picked` lists the strategies a
 * run tests, in pick order.
 */
export function sharedProps(saved: unknown, legacy: Readonly<Record<string, { props?: PropValues }>>, picked: readonly string[]): PropValues {
    if (saved && typeof saved === 'object' && !Array.isArray(saved)) return { ...(saved as PropValues) };
    for (const id of picked) {
        const props = legacy[id]?.props;
        if (props && typeof props === 'object' && !Array.isArray(props) && Object.keys(props).length) return { ...props };
    }
    return {};
}
