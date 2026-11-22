import { registerSettingsSection } from '../src/plugin';
import { SOUNDS, isSoundId, playSound, type SoundId } from './sounds';

/** What the tags of trade lines read: the account currency, R multiples, or percent. */
export type LineValues = 'money' | 'r' | 'percent';

export interface TradeDisplay {
    /** The Sell / Buy strip under each chart's symbol. */
    oneClick: boolean;
    lineValues: LineValues;
    /** A sound when an order fills. */
    sound: boolean;
    /** 0–100. */
    volume: number;
    entrySound: SoundId;
    tpSound: SoundId;
    slSound: SoundId;
}

const KEY = 'vela-desktop-trade-display';
const DEFAULTS: TradeDisplay = {
    oneClick: true,
    lineValues: 'money',
    sound: true,
    volume: 60,
    entrySound: 'order-filled',
    tpSound: 'level-up',
    slSound: 'knockout',
};

function load(): TradeDisplay {
    try {
        const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<TradeDisplay> | null;
        return {
            oneClick: typeof raw?.oneClick === 'boolean' ? raw.oneClick : DEFAULTS.oneClick,
            lineValues: raw?.lineValues === 'r' || raw?.lineValues === 'percent' || raw?.lineValues === 'money' ? raw.lineValues : DEFAULTS.lineValues,
            sound: typeof raw?.sound === 'boolean' ? raw.sound : DEFAULTS.sound,
            volume: typeof raw?.volume === 'number' && raw.volume >= 0 && raw.volume <= 100 ? raw.volume : DEFAULTS.volume,
            entrySound: isSoundId(raw?.entrySound) ? raw.entrySound : DEFAULTS.entrySound,
            tpSound: isSoundId(raw?.tpSound) ? raw.tpSound : DEFAULTS.tpSound,
            slSound: isSoundId(raw?.slSound) ? raw.slSound : DEFAULTS.slSound,
        };
    } catch {
        return { ...DEFAULTS };
    }
}

let current: TradeDisplay | null = null;
const listeners = new Set<() => void>();

/** The trading display settings every tab shares, kept across restarts. */
export const tradeDisplay = {
    get(): TradeDisplay {
        return (current ??= load());
    },
    set(patch: Partial<TradeDisplay>): void {
        current = { ...tradeDisplay.get(), ...patch };
        try {
            localStorage.setItem(KEY, JSON.stringify(current));
        } catch {
            // storage blocked: the setting holds until the app closes
        }
        for (const cb of [...listeners]) cb();
    },
    on(cb: () => void): () => void {
        listeners.add(cb);
        return () => listeners.delete(cb);
    },
};

const sign = (v: number): string => (v >= 0 ? '+' : '−');

const STOPS_KEY = 'vela-desktop-initial-stops';
/** How many positions' first stops are kept: the oldest go first. */
const STOPS_KEPT = 200;
let stops: Record<string, number> | null = null;

/**
 * The stop loss a position started with, which stays its 1R after the stop moves (to break-even,
 * say): the first stop seen on the losing side of the entry, remembered across restarts. Before
 * the position has had one, its current stop.
 */
export function initialStop(ticket: number, side: 'buy' | 'sell', entry: number, sl: number): number {
    if (!stops) {
        try {
            const raw = JSON.parse(localStorage.getItem(STOPS_KEY) ?? '{}') as unknown;
            stops = raw && typeof raw === 'object' ? (raw as Record<string, number>) : {};
        } catch {
            stops = {};
        }
    }
    const known = stops[ticket];
    if (typeof known === 'number' && known > 0) return known;
    if (!(sl > 0) || (entry - sl) * (side === 'buy' ? 1 : -1) <= 0) return sl;
    stops[ticket] = sl;
    const keys = Object.keys(stops);
    for (const k of keys.slice(0, Math.max(0, keys.length - STOPS_KEPT))) delete stops[k];
    try {
        localStorage.setItem(STOPS_KEY, JSON.stringify(stops));
    } catch {
        // storage blocked: remembered until the app closes
    }
    return sl;
}

/**
 * What a stop loss or take profit tag reads in `mode`, or null for the money estimate: R is the
 * exit's distance in multiples of the risk to the stop loss (a take profit at twice the stop's
 * distance reads +2.00R); percent is the price's move from the entry. R needs a stop loss on
 * the losing side of the entry.
 */
export function exitValue(mode: LineValues, side: 'buy' | 'sell', entry: number, exit: number, sl: number): string | null {
    if (mode === 'money' || !(entry > 0) || !(exit > 0)) return null;
    const dir = side === 'buy' ? 1 : -1;
    const gain = (exit - entry) * dir;
    if (mode === 'percent') return `${sign(gain)}${Math.abs((gain / entry) * 100).toFixed(2)}%`;
    const risk = sl > 0 ? (entry - sl) * dir : 0;
    return risk > 0 ? `${sign(gain)}${Math.abs(gain / risk).toFixed(2)}R` : null;
}

/**
 * What an open position's entry tag reads in `mode` at the current `price`, or null for the
 * floating profit: the R reached so far (needs a stop loss on the losing side), or how far
 * the price has come toward the take profit (needs one).
 */
export function entryValue(mode: LineValues, side: 'buy' | 'sell', entry: number, price: number, sl: number, tp: number): string | null {
    if (mode === 'money' || !(entry > 0) || !(price > 0)) return null;
    const dir = side === 'buy' ? 1 : -1;
    const gain = (price - entry) * dir;
    if (mode === 'r') {
        const risk = sl > 0 ? (entry - sl) * dir : 0;
        return risk > 0 ? `${sign(gain)}${Math.abs(gain / risk).toFixed(2)}R` : null;
    }
    const target = tp > 0 ? (tp - entry) * dir : 0;
    return target > 0 ? `${Math.round((gain / target) * 100)}% to TP` : null;
}

type SoundSetting = 'entrySound' | 'tpSound' | 'slSound';

/** A sound picker: the pick plays, so the user hears what they chose. */
const soundRow = (label: string, id: string, key: SoundSetting) =>
    ({
        kind: 'select',
        label,
        id,
        options: SOUNDS.map((s) => [s.id, s.name] as const),
        get: () => tradeDisplay.get()[key],
        set: (v: string) => {
            if (!isSoundId(v)) return;
            tradeDisplay.set({ [key]: v });
            playSound(v, tradeDisplay.get().volume);
        },
    }) as const;

/** The Trading tab of the chart settings. */
export function registerTradeSettings(): () => void {
    return registerSettingsSection({
        id: 'desktop.trading',
        title: 'Trading',
        placement: 'end',
        rows: () => [
            {
                kind: 'toggle',
                label: 'One-click Buy and Sell',
                id: 'one-click',
                get: () => tradeDisplay.get().oneClick,
                set: (v) => tradeDisplay.set({ oneClick: v }),
            },
            {
                kind: 'select',
                label: 'Values on trade lines',
                id: 'line-values',
                options: [
                    ['money', 'Profit and loss'],
                    ['r', 'R multiple'],
                    ['percent', 'Percent'],
                ],
                get: () => tradeDisplay.get().lineValues,
                set: (v) => tradeDisplay.set({ lineValues: v === 'r' || v === 'percent' ? v : 'money' }),
            },
            {
                kind: 'toggle',
                label: 'Execution sound',
                id: 'execution-sound',
                get: () => tradeDisplay.get().sound,
                set: (v) => tradeDisplay.set({ sound: v }),
                slider: {
                    label: 'Volume',
                    icon: 'volume',
                    min: 0,
                    max: 100,
                    get: () => tradeDisplay.get().volume,
                    // Plays the entry sound at the new volume, as a sample of it.
                    set: (v) => {
                        tradeDisplay.set({ volume: v });
                        playSound(tradeDisplay.get().entrySound, v);
                    },
                },
            },
            soundRow('Entry filled', 'entry-sound', 'entrySound'),
            soundRow('Take profit hit', 'tp-sound', 'tpSound'),
            soundRow('Stop loss hit', 'sl-sound', 'slSound'),
        ],
    });
}
