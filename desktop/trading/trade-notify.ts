import type { Mt5Position, Mt5Snapshot } from '../../src/data/providers/mt5';
import type { TradeFeed } from './trade-feed';
import { tradeDisplay, telegramTarget } from './trade-display';
import { formatPrice, money } from '../lib/format';
import { notifySystem } from '../lib/notify';
import { sendTelegram, sendTelegramPhoto } from '../lib/telegram';
import type { Vela } from '../../src/Vela';
import { accountText, chartImage } from './telegram-bot';

/** A fill worth a notification: its title and one line of detail. */
export interface FillNotice {
    title: string;
    body: string;
}

const lots = (p: Mt5Position): string => `${p.symbol} ${p.side} ${p.volume}`;

/**
 * The fills between two snapshots of one account: positions that opened or grew, and positions
 * that closed or shrank, read from the position as last seen. Another account, or a missing
 * snapshot, is a login or a reconnect: no fills.
 */
export function fillNotices(prev: Mt5Snapshot | null, next: Mt5Snapshot | null): FillNotice[] {
    if (!prev || !next) return [];
    if (prev.account.login !== next.account.login || prev.account.server !== next.account.server) return [];
    const out: FillNotice[] = [];
    const after = new Map(next.positions.map((p) => [p.ticket, p]));
    const before = new Map(prev.positions.map((p) => [p.ticket, p]));
    const currency = next.account.currency;
    for (const p of prev.positions) {
        const now = after.get(p.ticket);
        if (now && now.volume >= p.volume) continue;
        const closed = now ? Number((p.volume - now.volume).toFixed(8)) : p.volume;
        // The share of the floating result the closed part took, as last seen.
        const result = ((p.profit + p.swap) * closed) / p.volume;
        const near = (level: number): boolean => level > 0 && Math.abs(p.current - level) <= Math.abs(p.current - p.price) * 0.1;
        const why = near(p.sl) ? 'Stop loss hit' : near(p.tp) ? 'Take profit hit' : now ? 'Position partly closed' : 'Position closed';
        out.push({ title: why, body: `${p.symbol} ${p.side} ${closed} at ${formatPrice(p.current, p.digits)}: ${result >= 0 ? '+' : '−'}${money(Math.abs(result))} ${currency}` });
    }
    for (const p of next.positions) {
        const was = before.get(p.ticket);
        if (was && p.volume <= was.volume) continue;
        out.push({ title: 'Order filled', body: `${lots(p)} at ${formatPrice(p.price, p.digits)}` });
    }
    return out;
}

/**
 * A notification on every channel that is on: the system's, and Telegram, where `chart`'s picture
 * and the `account` it concerns come with it. Telegram failures are silent, like the system's.
 */
export function sendNotice(title: string, body: string, chart?: Vela, account?: Mt5Snapshot['account']): void {
    const s = tradeDisplay.get();
    if (s.notify) notifySystem(title, body);
    if (!s.telegram) return;
    const text = account ? `${title}\n${body}\n\n${accountText(account)}` : `${title}\n${body}`;
    void (async () => {
        const to = await telegramTarget();
        if (!to) return;
        const shot = chart && (await chartImage(chart).catch(() => null));
        await (shot ? sendTelegramPhoto(to.token, to.chat, shot.photo, text) : sendTelegram(to.token, to.chat, text));
    })().catch(() => {});
}

/** Sends a notification for every fill on the terminal's account while notifications are on. */
export function registerTradeNotify(live: TradeFeed): void {
    let last: Mt5Snapshot | null = live.snapshot;
    live.on((next) => {
        const s = tradeDisplay.get();
        const notices = s.notify || s.telegram ? fillNotices(last, next) : [];
        // Keep the last known positions through a dropped snapshot, so a fill during a reconnect still reports.
        if (next) last = next;
        for (const n of notices) sendNotice(n.title, n.body, undefined, next?.account);
    });
}
