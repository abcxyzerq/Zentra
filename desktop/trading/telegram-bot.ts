import type { Mt5Snapshot } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import type { ThemeId } from '../../src/core/options';
import { parseTimeframe, timeframeLabel } from '../../src/widget/timeframe';
import { chartSymbol, type TradeFeed } from './trade-feed';
import type { ChartShot, PictureRequest } from './chart-picture';
import { tradeDisplay, telegramTarget } from './trade-display';
import { formatPrice, money } from '../lib/format';
import { sendTelegram, sendTelegramPhoto, setTelegramCommands, telegramUpdates } from '../lib/telegram';
import { calendarCard, cardPng, listCard, signedMoney, statsCard, summaryCard, tradeRows, type Card, type ListRow } from '../journal/cards';
import { accountKey, accountTrades, dayKey, type JournalTrade } from '../journal/model';
import type { JournalStore } from '../journal/store';

// The bot answers commands from the chat it notifies, and only from it, while Zentra is open.
// It only reports: nothing it does changes the account.

export const BOT_COMMANDS = [
    { command: 'summary', description: 'Net P&L and its curve, today, open positions, balance and equity' },
    { command: 'stats', description: 'Win rate, profit factor, expectancy, drawdown and streaks' },
    { command: 'trades', description: 'The latest closed trades' },
    { command: 'calendar', description: 'Daily P&L this month, or /calendar 2026-11' },
    { command: 'positions', description: 'Open positions' },
    { command: 'alerts', description: 'Price alerts that are set' },
    { command: 'chart', description: 'Picture of the chart in front, or /chart EURUSD H1 Preset; /chart default-preset set Preset' },
] as const;

const HELP = ['Zentra answers:', ...BOT_COMMANDS.map((c) => `/${c.command}: ${c.description}`)].join('\n');

/** A command and its arguments as typed; null for anything that is not a command. */
export function parseCommand(text: string): { name: string; args: string[] } | null {
    const [head = '', ...args] = text.trim().split(/\s+/);
    const m = /^\/([a-z][a-z-]*)(?:@\w+)?$/i.exec(head);
    return m ? { name: m[1]!.toLowerCase(), args } : null;
}

const MT5_UNIT: Record<string, string> = { MN: 'M', M: '', H: 'H', D: 'D', W: 'W' };

/**
 * The chart timeframe a user typed after /chart, or null when it reads as none. Takes the
 * terminal's names (M15, H1, D1, MN1) and the chart's (15, 4h, 1D, 1M = one month), with a
 * lower-case `m` read as minutes, the way traders write it.
 */
export function parseChartTimeframe(text: string): string | null {
    const mt5 = /^(MN|M|H|D|W)(\d+)$/i.exec(text);
    const typed = mt5 ? `${mt5[2]}${MT5_UNIT[mt5[1]!.toUpperCase()]}` : text.replace(/^(\d+)m$/, '$1');
    const tf = parseTimeframe(typed);
    return tf.valid ? tf.canonical! : null;
}

/** A layout preset the user saved in Zentra. */
export interface SavedPreset {
    name: string;
    state: unknown;
}

/** The preset written `name`, whatever its case. */
export function findPreset(presets: readonly SavedPreset[], name: string): SavedPreset | undefined {
    const want = name.trim().toLowerCase();
    return presets.find((p) => p.name.toLowerCase() === want);
}

/** Names a picture without a preset, overriding a default one. */
const NO_PRESET = 'none';

/**
 * What /chart asks for: `/chart SYMBOL [TIMEFRAME] [PRESET]`. A preset's name may hold spaces;
 * a second word that reads as no timeframe starts the preset's name.
 */
export function parseChartArgs(args: readonly string[]): { symbol: string; timeframe: string | null; preset: string } {
    const [first = '', second = '', ...more] = args;
    const timeframe = second ? parseChartTimeframe(second) : null;
    const preset = (timeframe ? more : [second, ...more]).join(' ').trim();
    return { symbol: first.toUpperCase(), timeframe, preset };
}

const presetList = (presets: readonly SavedPreset[]): string =>
    presets.length ? `Presets: ${presets.map((p) => p.name).join(', ')}.` : 'No presets are saved in Zentra yet: save one from Presets in the top bar.';

/**
 * `/chart default-preset [set NAME | clear]`: the preset /chart draws with when the command names
 * none. Returns the reply, and the new default ('' for none) when it changes.
 */
export function defaultPresetCommand(args: readonly string[], presets: readonly SavedPreset[], current: string): { text: string; next?: string } {
    const verb = (args[0] ?? '').toLowerCase();
    const name = args.slice(1).join(' ').trim();
    if (verb === 'clear') return { text: '/chart now shows the candles alone unless you name a preset.', next: '' };
    if (verb === 'set') {
        const found = name ? findPreset(presets, name) : undefined;
        if (!found) return { text: `${name ? `No preset is named "${name}".` : 'Name the preset: /chart default-preset set NAME.'} ${presetList(presets)}` };
        return { text: `/chart now draws with the "${found.name}" preset unless you name another.`, next: found.name };
    }
    const now = current ? `/chart draws with the "${current}" preset unless you name another.` : '/chart shows the candles alone unless you name a preset.';
    return { text: `${now} ${presetList(presets)}\nChange it with /chart default-preset set NAME, or /chart default-preset clear.` };
}

/** Which account, and what it holds: the lines every notification ends with. */
export function accountText(a: Mt5Snapshot['account']): string {
    return [`Account ${a.login} · ${a.server} (${a.mode})`, `Balance ${money(a.balance)} ${a.currency} · Equity ${money(a.equity)} ${a.currency}`].join('\n');
}

/** The open positions as card rows: side, size, entry and levels, and the floating result. */
export function positionRows(snap: Mt5Snapshot): ListRow[] {
    return snap.positions.map((p) => {
        const price = (v: number): string => formatPrice(v, p.digits);
        const levels = [`@ ${price(p.price)}`, p.sl > 0 ? `SL ${price(p.sl)}` : '', p.tp > 0 ? `TP ${price(p.tp)}` : ''].filter(Boolean).join(' · ');
        return { main: `${p.symbol} · ${p.side} ${p.volume}`, sub: levels, value: p.profit + p.swap };
    });
}

/** The price alerts as card rows, one per symbol. */
export function alertRows(alerts: ReadonlyArray<{ symbol: string; price: number }>): ListRow[] {
    const by = new Map<string, number[]>();
    for (const a of alerts) by.set(a.symbol, [...(by.get(a.symbol) ?? []), a.price]);
    return [...by].map(([symbol, prices]) => ({ main: symbol, sub: prices.join(' · ') }));
}

/** The month /calendar shows: `YYYY-MM` as typed, or the month of `now`; null for anything else. */
export function calendarMonth(arg: string | undefined, now = Date.now()): string | null {
    if (!arg) return dayKey(now).slice(0, 7);
    const m = /^(\d{4})-(\d{1,2})$/.exec(arg);
    return m && +m[2]! >= 1 && +m[2]! <= 12 ? `${m[1]}-${m[2]!.padStart(2, '0')}` : null;
}

/** The chart as a PNG, with its symbol and timeframe as a caption; null when it has nothing drawn (a hidden tab). */
export async function chartImage(chart: Vela): Promise<{ photo: Blob; caption: string } | null> {
    const url = chart.renderer.screenshot();
    if (!url || url.length < 100) return null;
    const photo = await (await fetch(url)).blob();
    return { photo, caption: `${chartSymbol(chart)} · ${timeframeLabel(chart.market.timeframe ?? '')}` };
}

export interface BotSources {
    live: TradeFeed;
    /** The journal: the cards read the logged-in account's trades from it. */
    journal: JournalStore;
    /** The chart in front, or with a symbol, an open chart of it (the tab in front's first). */
    chart(symbol: string): Vela | undefined;
    /** Draws /chart's picture. */
    picture(req: PictureRequest): Promise<ChartShot | null>;
    /** The saved layout presets /chart can draw with. */
    presets(): readonly SavedPreset[];
    /** The tab in front's theme, for a picture without a preset. */
    theme(): ThemeId | undefined;
    alerts(): ReadonlyArray<{ symbol: string; price: number }>;
}

/** Commands sent while Zentra was closed are answered once it opens, unless they are older than this. */
const STALE_S = 600;
const POLL_S = 25;
const RETRY_MS = 5_000;

/** Answers the bot's commands while **Telegram notifications** is on. Main window only: Telegram serves one reader per bot. */
export function registerTelegramBot(src: BotSources): void {
    let abort: AbortController | null = null;
    let offset = 0;
    let menuFor = '';
    // A changed token or a switch turned off takes effect now, not when the long poll ends.
    tradeDisplay.on(() => abort?.abort());
    const wait = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

    const answer = async (name: string, args: readonly string[], token: string, chat: string): Promise<void> => {
        const say = (text: string): Promise<void> => sendTelegram(token, chat, text);
        const send = async (card: Card, caption: string): Promise<void> => sendTelegramPhoto(token, chat, await cardPng(card), caption);
        const snap = src.live.snapshot;
        /** The logged-in account's name and closed trades, read up to now; the saved ones when the terminal cannot send its history. */
        const journal = async (account: Mt5Snapshot['account']): Promise<{ name: string; trades: JournalTrade[] }> => {
            await src.journal.sync(account).catch(() => 0);
            const key = accountKey(account.login, account.server);
            const alias = src.journal.data.accounts[key]?.alias;
            return { name: `${alias ? `${alias} · ` : ''}${account.login}`, trades: accountTrades(src.journal.data, key) };
        };
        if (name === 'chart' && args[0]?.toLowerCase() === 'default-preset') {
            const r = defaultPresetCommand(args.slice(1), src.presets(), tradeDisplay.get().telegramPreset);
            if (r.next != null) tradeDisplay.set({ telegramPreset: r.next });
            await say(r.text);
        } else if (name === 'chart') {
            const ask = parseChartArgs(args);
            const presets = src.presets();
            // A preset the command names must exist; a default one that was deleted since is left out.
            const named = ask.preset.toLowerCase() === NO_PRESET ? null : ask.preset;
            const preset = named === null ? undefined : findPreset(presets, named || tradeDisplay.get().telegramPreset);
            if (named && !preset) return say(`"${named}" is neither a timeframe nor a saved preset. ${presetList(presets)}`);
            // An open chart of the symbol gives its exact name and timeframe; otherwise the one in
            // front's timeframe, unless a preset brings its own.
            const open = src.chart(ask.symbol);
            const symbol = open?.market.symbol ?? ask.symbol;
            const timeframe = ask.timeframe ?? (preset ? undefined : (open?.market.timeframe ?? src.chart('')?.market.timeframe));
            const shot = symbol ? await src.picture({ symbol, timeframe, theme: src.theme(), preset: preset?.state }) : null;
            if (shot) await sendTelegramPhoto(token, chat, shot.photo, preset ? `${shot.caption} · ${preset.name}` : shot.caption);
            else await say(ask.symbol ? `Zentra could not load a chart of ${ask.symbol}.` : 'No chart is in view in Zentra.');
        } else if (name === 'summary' || name === 'stats' || name === 'trades' || name === 'calendar' || name === 'positions') {
            if (!snap) return say('Zentra is not connected to MetaTrader 5.');
            const a = snap.account;
            if (name === 'positions') {
                const floating = snap.positions.reduce((sum, p) => sum + p.profit + p.swap, 0);
                return send(listCard('Open positions', `${a.login} · ${snap.positions.length} open`, positionRows(snap), 'No open positions.'), `Open ${signedMoney(floating)} ${a.currency}`);
            }
            const month = name === 'calendar' ? calendarMonth(args[0]) : null;
            if (name === 'calendar' && !month) return say('Name the month as /calendar 2026-11, or send /calendar for this one.');
            const { name: who, trades } = await journal(a);
            if (name === 'summary') {
                const floating = snap.positions.reduce((sum, p) => sum + p.profit + p.swap, 0);
                const net = trades.reduce((sum, t) => sum + t.net, 0);
                return send(summaryCard({ account: who, currency: a.currency, trades, balance: a.balance, equity: a.equity, floating, positions: snap.positions.length }), `Net P&L ${signedMoney(net)} ${a.currency} · ${who}`);
            }
            if (name === 'stats') return send(statsCard(who, trades), `Performance · ${who}`);
            if (name === 'trades') return send(listCard('Recent trades', who, tradeRows(trades), 'No closed trades yet.'), `Recent trades · ${who}`);
            await send(calendarCard(who, month!, trades), `Calendar ${month} · ${who}`);
        } else if (name === 'alerts') {
            const alerts = src.alerts();
            await send(listCard('Price alerts', `${alerts.length} set`, alertRows(alerts), 'No price alerts.'), `${alerts.length} price alert${alerts.length === 1 ? '' : 's'}`);
        } else await say(HELP);
    };

    void (async () => {
        for (;;) {
            const to = tradeDisplay.get().telegram ? await telegramTarget().catch(() => null) : null;
            if (!to) {
                await wait(RETRY_MS);
                continue;
            }
            if (menuFor !== to.token) {
                menuFor = to.token;
                offset = 0;
                void setTelegramCommands(to.token, BOT_COMMANDS).catch(() => {});
            }
            const ctrl = (abort = new AbortController());
            try {
                const updates = await telegramUpdates(to.token, offset, POLL_S, ctrl.signal);
                for (const u of updates) {
                    offset = u.update_id + 1;
                    const m = u.message;
                    // Anyone can find the bot and write to it: only the user's own chat is answered.
                    if (!m?.text || String(m.chat.id) !== to.chat || Date.now() / 1000 - m.date > STALE_S) continue;
                    const cmd = parseCommand(m.text);
                    if (!cmd) continue;
                    await answer(cmd.name, cmd.args, to.token, to.chat).catch((err: Error) => sendTelegram(to.token, to.chat, `Zentra could not answer: ${err.message}`).catch(() => {}));
                }
            } catch {
                if (!ctrl.signal.aborted) await wait(RETRY_MS);
            } finally {
                abort = null;
            }
        }
    })();
}
