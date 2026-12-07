import { registerSettingsSection } from '../../src/plugin';
import { SOUNDS, isSoundId, playSound, type SoundId } from './sounds';
import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';
import { notifySystem } from '../lib/notify';
import { findTelegramChat, sendTelegram } from '../lib/telegram';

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
    /** A system notification for price alerts and fills. */
    notify: boolean;
    /** The account's closed trades of the last `closedTradesDays` days, drawn on the chart. */
    closedTrades: boolean;
    closedTradesDays: number;
    /** The same notifications as Telegram messages from the user's bot, to the chat that last wrote to it. */
    telegram: boolean;
    telegramToken: string;
    /** Found from the bot's updates once the user has sent it /start; '' until then. */
    telegramChat: string;
    /** The layout preset the bot's /chart draws with when the command names none; '' for none. */
    telegramPreset: string;
}

export const CLOSED_TRADE_DAYS = [1, 3, 7, 30];
const pick = (v: unknown, options: number[], fallback: number): number => (typeof v === 'number' && options.includes(v) ? v : fallback);

const KEY = 'vela-desktop-trade-display';
const DEFAULTS: TradeDisplay = {
    oneClick: true,
    lineValues: 'money',
    sound: true,
    volume: 60,
    entrySound: 'order-filled',
    tpSound: 'level-up',
    slSound: 'knockout',
    notify: true,
    closedTrades: true,
    closedTradesDays: 7,
    telegram: false,
    telegramToken: '',
    telegramChat: '',
    telegramPreset: '',
};

function load(): TradeDisplay {
    const raw = readJson(KEY) as Partial<TradeDisplay> | null;
    return {
        oneClick: typeof raw?.oneClick === 'boolean' ? raw.oneClick : DEFAULTS.oneClick,
        lineValues: raw?.lineValues === 'r' || raw?.lineValues === 'percent' || raw?.lineValues === 'money' ? raw.lineValues : DEFAULTS.lineValues,
        sound: typeof raw?.sound === 'boolean' ? raw.sound : DEFAULTS.sound,
        volume: typeof raw?.volume === 'number' && raw.volume >= 0 && raw.volume <= 100 ? raw.volume : DEFAULTS.volume,
        entrySound: isSoundId(raw?.entrySound) ? raw.entrySound : DEFAULTS.entrySound,
        tpSound: isSoundId(raw?.tpSound) ? raw.tpSound : DEFAULTS.tpSound,
        slSound: isSoundId(raw?.slSound) ? raw.slSound : DEFAULTS.slSound,
        notify: typeof raw?.notify === 'boolean' ? raw.notify : DEFAULTS.notify,
        closedTrades: typeof raw?.closedTrades === 'boolean' ? raw.closedTrades : DEFAULTS.closedTrades,
        closedTradesDays: pick(raw?.closedTradesDays, CLOSED_TRADE_DAYS, DEFAULTS.closedTradesDays),
        telegram: typeof raw?.telegram === 'boolean' ? raw.telegram : DEFAULTS.telegram,
        telegramToken: typeof raw?.telegramToken === 'string' ? raw.telegramToken : DEFAULTS.telegramToken,
        telegramChat: typeof raw?.telegramChat === 'string' ? raw.telegramChat : DEFAULTS.telegramChat,
        telegramPreset: typeof raw?.telegramPreset === 'string' ? raw.telegramPreset : DEFAULTS.telegramPreset,
    };
}

let current: TradeDisplay | null = null;
const changes = createEmitter();

/** The trading display settings every tab shares, kept across restarts. */
export const tradeDisplay = {
    get(): TradeDisplay {
        return (current ??= load());
    },
    set(patch: Partial<TradeDisplay>): void {
        current = { ...tradeDisplay.get(), ...patch };
        writeJson(KEY, current);
        changes.emit();
    },
    on: changes.on,
};

const TOKEN = /^\d+:[\w-]+$/;

/**
 * Finds the chat to message (the one that sent the bot /start) when none is known, and keeps it.
 * Null while the token is malformed or nobody has written to the bot yet.
 */
export async function telegramTarget(): Promise<{ token: string; chat: string } | null> {
    const { telegramToken: token, telegramChat } = tradeDisplay.get();
    if (!TOKEN.test(token)) return null;
    if (telegramChat) return { token, chat: telegramChat };
    const chat = await findTelegramChat(token);
    if (!chat || tradeDisplay.get().telegramToken !== token) return null;
    tradeDisplay.set({ telegramChat: chat });
    return { token, chat };
}

/** Says in Telegram that the bot is connected, or in a system notification what is missing. */
async function connectTelegram(): Promise<void> {
    try {
        const to = await telegramTarget();
        if (!to) {
            notifySystem('Telegram not connected', TOKEN.test(tradeDisplay.get().telegramToken) ? 'Send /start to your bot in Telegram, then turn Telegram notifications on again.' : 'Enter the token @BotFather gave your bot.');
            return;
        }
        await sendTelegram(to.token, to.chat, 'Zentra is connected: trade and price alert notifications arrive here.');
    } catch (err) {
        notifySystem('Telegram not connected', (err as Error).message);
    }
}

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
        const raw = readJson(STOPS_KEY);
        stops = raw && typeof raw === 'object' ? (raw as Record<string, number>) : {};
    }
    const known = stops[ticket];
    if (typeof known === 'number' && known > 0) return known;
    if (!(sl > 0) || (entry - sl) * (side === 'buy' ? 1 : -1) <= 0) return sl;
    stops[ticket] = sl;
    const keys = Object.keys(stops);
    for (const k of keys.slice(0, Math.max(0, keys.length - STOPS_KEPT))) delete stops[k];
    writeJson(STOPS_KEY, stops);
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
            {
                kind: 'toggle',
                label: 'System notifications',
                id: 'notify',
                get: () => tradeDisplay.get().notify,
                set: (v) => tradeDisplay.set({ notify: v }),
            },
            {
                kind: 'toggle',
                label: 'Telegram notifications',
                id: 'telegram',
                get: () => tradeDisplay.get().telegram,
                set: (v) => {
                    tradeDisplay.set({ telegram: v });
                    if (v) void connectTelegram();
                },
            },
            {
                kind: 'text',
                label: 'Telegram bot token',
                id: 'telegram-token',
                placeholder: '123456789:ABC…',
                get: () => tradeDisplay.get().telegramToken,
                set: (v) => {
                    tradeDisplay.set({ telegramToken: v.trim(), telegramChat: '' });
                    if (tradeDisplay.get().telegram) void connectTelegram();
                },
            },
            {
                kind: 'select',
                label: 'Closed trades on the chart',
                id: 'closed-trades',
                options: [['off', 'Hidden'], ...CLOSED_TRADE_DAYS.map((n) => [String(n), n === 1 ? 'Last day' : `Last ${n} days`] as const)],
                get: () => (tradeDisplay.get().closedTrades ? String(tradeDisplay.get().closedTradesDays) : 'off'),
                set: (v) =>
                    tradeDisplay.set(v === 'off' ? { closedTrades: false } : { closedTrades: true, closedTradesDays: pick(Number(v), CLOSED_TRADE_DAYS, 7) }),
            },
        ],
    });
}
