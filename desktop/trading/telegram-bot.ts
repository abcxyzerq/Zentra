import type { Mt5Snapshot } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import type { ThemeId } from '../../src/core/options';
import { parseTimeframe, timeframeLabel } from '../../src/widget/timeframe';
import { chartSymbol, type TradeFeed } from './trade-feed';
import type { ChartShot, PictureRequest } from './chart-picture';
import type { Deal } from './closed-trades';
import { tradeDisplay, telegramTarget } from './trade-display';
import { formatPrice, money } from '../lib/format';
import { sendTelegram, sendTelegramPhoto, setTelegramCommands, telegramUpdates } from '../lib/telegram';

// The bot answers commands from the chat it notifies, and only from it, while Zentra is open.
// It only reports: nothing it does changes the account.

export const BOT_COMMANDS = [
    { command: 'chart', description: 'Picture of the chart in front, or /chart EURUSD H1 Preset; /chart default-preset set Preset' },
    { command: 'summary', description: 'Balance, equity, open and closed results today' },
    { command: 'positions', description: 'Open positions' },
    { command: 'alerts', description: 'Price alerts that are set' },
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

const signed = (v: number, currency: string): string => `${v >= 0 ? '+' : '−'}${money(Math.abs(v))} ${currency}`;
const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`;

export function positionsText(snap: Mt5Snapshot): string {
    if (!snap.positions.length) return 'No open positions.';
    const c = snap.account.currency;
    return snap.positions
        .map((p) => {
            const price = (v: number): string => formatPrice(v, p.digits);
            const parts = [`${p.symbol} ${p.side} ${p.volume} @ ${price(p.price)}`];
            if (p.sl > 0) parts.push(`SL ${price(p.sl)}`);
            if (p.tp > 0) parts.push(`TP ${price(p.tp)}`);
            parts.push(signed(p.profit + p.swap, c));
            return parts.join(' · ');
        })
        .join('\n');
}

/** Which account, and what it holds: the lines every notification ends with. */
export function accountText(a: Mt5Snapshot['account']): string {
    return [`Account ${a.login} · ${a.server} (${a.mode})`, `Balance ${money(a.balance)} ${a.currency} · Equity ${money(a.equity)} ${a.currency}`].join('\n');
}

/** The account, its floating result, and the result of the trades closed since `dayStart` (epoch ms). */
export function summaryText(snap: Mt5Snapshot, deals: readonly Deal[], dayStart: number): string {
    const a = snap.account;
    const c = a.currency;
    const trades = deals.filter((d) => d.time >= dayStart && (d.type === 'buy' || d.type === 'sell'));
    const net = trades.reduce((sum, d) => sum + d.profit + d.swap + d.commission + d.fee, 0);
    const exits = trades.filter((d) => d.entry !== 'in').map((d) => d.profit + d.swap + d.commission + d.fee);
    const won = exits.filter((v) => v > 0).length;
    const floating = snap.positions.reduce((sum, p) => sum + p.profit + p.swap, 0);
    return [
        `Account ${a.login} · ${a.server} (${a.mode})`,
        `Balance ${money(a.balance)} ${c}`,
        `Equity ${money(a.equity)} ${c}`,
        `Open: ${signed(floating, c)} · ${plural(snap.positions.length, 'position')}`,
        `Closed today: ${signed(net, c)} · ${plural(exits.length, 'exit')} (${won} won, ${exits.length - won} lost)`,
    ].join('\n');
}

export function alertsText(alerts: ReadonlyArray<{ symbol: string; price: number }>): string {
    if (!alerts.length) return 'No price alerts.';
    const by = new Map<string, number[]>();
    for (const a of alerts) by.set(a.symbol, [...(by.get(a.symbol) ?? []), a.price]);
    return [...by].map(([symbol, prices]) => `${symbol}: ${prices.join(', ')}`).join('\n');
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
    deals(from: number): Promise<Deal[]>;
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
        const snap = src.live.snapshot;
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
        } else if (name === 'summary' || name === 'positions') {
            if (!snap) return say('Zentra is not connected to MetaTrader 5.');
            if (name === 'positions') return say(positionsText(snap));
            const dayStart = new Date().setHours(0, 0, 0, 0);
            await say(summaryText(snap, await src.deals(dayStart), dayStart));
        } else if (name === 'alerts') await say(alertsText(src.alerts()));
        else await say(HELP);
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
