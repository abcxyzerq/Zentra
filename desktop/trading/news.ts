import { readJson, writeJson } from '../lib/storage';
import { tauri } from '../lib/tauri';

// The week's high-impact economic news, for the trade guard's news check. The feed is a public
// weekly calendar that sends no CORS headers: the desktop shell fetches it (`news_calendar`), and the
// browser preview goes through the dev server's `/ff-calendar` proxy.

export interface NewsEvent {
    /** Epoch ms UTC. */
    time: number;
    /** The currency it moves, such as `USD`; `All` moves every market. */
    currency: string;
    title: string;
}

/** The currencies the calendar reports on. */
const CALENDAR_CURRENCIES = ['USD', 'EUR', 'GBP', 'JPY', 'AUD', 'NZD', 'CAD', 'CHF', 'CNY'];
const CACHE_KEY = 'zentra-news-calendar';
/** The feed updates a few times a day and rate-limits busy clients: once an hour is plenty. */
const REFRESH_MS = 60 * 60_000;
/** After a failed load, try again this much later. */
const RETRY_MS = 5 * 60_000;

/** The high-impact events of the feed's JSON; anything malformed is skipped. */
export function parseCalendar(json: unknown): NewsEvent[] {
    if (!Array.isArray(json)) return [];
    return json.flatMap((e: unknown) => {
        const { impact, country, date, title } = (e ?? {}) as Record<string, unknown>;
        const time = typeof date === 'string' ? Date.parse(date) : NaN;
        return impact === 'High' && typeof country === 'string' && Number.isFinite(time) ? [{ time, currency: country.toUpperCase(), title: typeof title === 'string' ? title : '' }] : [];
    });
}

/** The currencies whose news moves `symbol`: those in its name (EURUSD, XAUUSD), plus its profit currency (an index's). */
export function symbolCurrencies(symbol: string, currencyProfit = ''): string[] {
    const name = symbol.toUpperCase();
    const found = new Set(CALENDAR_CURRENCIES.filter((c) => name.includes(c)));
    if (currencyProfit) found.add(currencyProfit.toUpperCase());
    return [...found];
}

/** The first event on `currencies` within `minutes` of `now`, either side. */
export function newsNear(events: readonly NewsEvent[], currencies: readonly string[], now: number, minutes: number): NewsEvent | undefined {
    const span = minutes * 60_000;
    return events.find((e) => Math.abs(e.time - now) <= span && (e.currency === 'ALL' || currencies.includes(e.currency)));
}

export interface NewsCalendar {
    events(): readonly NewsEvent[];
    /** Why the calendar could not be loaded, or '' when it is loaded. */
    readonly error: string;
    /** Loads the calendar the first time and keeps it fresh after; nothing is fetched before. */
    start(): void;
}

async function download(): Promise<unknown> {
    const shell = tauri();
    const text = shell ? await shell.core.invoke<string>('news_calendar') : await fetch('/ff-calendar/ff_calendar_thisweek.json').then((r) => (r.ok ? r.text() : Promise.reject(new Error(`HTTP ${r.status}`))));
    return JSON.parse(text) as unknown;
}

export function createNewsCalendar(load: () => Promise<unknown> = download): NewsCalendar {
    const cached = readJson(CACHE_KEY) as { at?: unknown; events?: unknown } | null;
    const isEvent = (e: unknown): e is NewsEvent => typeof (e as NewsEvent)?.time === 'number' && typeof (e as NewsEvent).currency === 'string' && typeof (e as NewsEvent).title === 'string';
    let events: NewsEvent[] = Array.isArray(cached?.events) ? cached.events.filter(isEvent) : [];
    let at = typeof cached?.at === 'number' ? cached.at : 0;
    let error = '';
    let started = false;
    const refresh = (): void => {
        load().then(
            (json) => {
                if (!Array.isArray(json)) throw new Error('unexpected reply');
                events = parseCalendar(json);
                at = Date.now();
                error = '';
                writeJson(CACHE_KEY, { at, events });
                setTimeout(refresh, REFRESH_MS);
            },
        ).catch((err: unknown) => {
            error = err instanceof Error ? err.message : String(err);
            setTimeout(refresh, RETRY_MS);
        });
    };
    return {
        events: () => events,
        get error() {
            return error;
        },
        start() {
            if (started) return;
            started = true;
            const age = Date.now() - at;
            if (age < REFRESH_MS && events.length) setTimeout(refresh, REFRESH_MS - age);
            else refresh();
        },
    };
}
