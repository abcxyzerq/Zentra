// Where the replay's Go to lands: the next opening of a trading session, the next day or
// week, all in local market time, daylight saving included.

export type SessionId = 'asia' | 'london' | 'newyork';

/** Each session opens at this local hour on weekdays: Tokyo 09:00, London 08:00, New York 08:00. */
export const SESSIONS: Readonly<Record<SessionId, { zone: string; hour: number }>> = {
    asia: { zone: 'Asia/Tokyo', hour: 9 },
    london: { zone: 'Europe/London', hour: 8 },
    newyork: { zone: 'America/New_York', hour: 8 },
};

const DAY = 86_400_000;
const formatters = new Map<string, Intl.DateTimeFormat>();

/** The wall-clock fields of `time` in `zone`. */
function fields(time: number, zone: string): { y: number; m: number; d: number; h: number; min: number; weekday: number } {
    let f = formatters.get(zone);
    if (!f) {
        f = new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric', weekday: 'short' });
        formatters.set(zone, f);
    }
    const parts = Object.fromEntries(f.formatToParts(time).map((p) => [p.type, p.value]));
    const weekday = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].indexOf(parts.weekday!);
    return { y: +parts.year!, m: +parts.month!, d: +parts.day!, h: +parts.hour!, min: +parts.minute!, weekday };
}

/** Epoch ms of a wall-clock time in `zone` (`m` from 1). */
export function zonedTime(y: number, m: number, d: number, h: number, min: number, zone: string): number {
    const wall = Date.UTC(y, m - 1, d, h, min);
    let t = wall;
    // Two passes settle the offset on either side of a daylight-saving change.
    for (let i = 0; i < 2; i++) {
        const f = fields(t, zone);
        t -= Date.UTC(f.y, f.m - 1, f.d, f.h, f.min) - wall;
    }
    return t;
}

/** The first weekday at `hour`:00 in `zone` after `after`. */
function nextLocal(after: number, zone: string, hour: number, weekdaysOnly: boolean, weekday?: number): number {
    const start = fields(after, zone);
    for (let i = 0; i < 15; i++) {
        const day = new Date(Date.UTC(start.y, start.m - 1, start.d + i));
        const t = zonedTime(day.getUTCFullYear(), day.getUTCMonth() + 1, day.getUTCDate(), hour, 0, zone);
        const wd = fields(t, zone).weekday;
        if (t <= after) continue;
        if (weekday != null ? wd !== weekday : weekdaysOnly && (wd === 0 || wd === 6)) continue;
        return t;
    }
    return after + DAY;
}

/** When `session` next opens after `after`; with no session given, whichever opens first. */
export function nextSessionOpen(after: number, session?: SessionId): number {
    const ids = session ? [session] : (Object.keys(SESSIONS) as SessionId[]);
    return Math.min(...ids.map((id) => nextLocal(after, SESSIONS[id].zone, SESSIONS[id].hour, true)));
}

/** The next weekday's 00:00 in `zone`. */
export function nextDay(after: number, zone: string): number {
    return nextLocal(after, zone, 0, true);
}

/** The next Monday's 00:00 in `zone`. */
export function nextWeek(after: number, zone: string): number {
    return nextLocal(after, zone, 0, false, 1);
}

/** `YYYY-MM-DDTHH:mm`, as a date-time field reads and writes it, of `time` in `zone`. */
export function toLocalInput(time: number, zone: string): string {
    const f = fields(time, zone);
    const p = (v: number): string => String(v).padStart(2, '0');
    return `${f.y}-${p(f.m)}-${p(f.d)}T${p(f.h)}:${p(f.min)}`;
}

/** The time a date-time field's `YYYY-MM-DDTHH:mm` names in `zone`; null when it names none. */
export function fromLocalInput(value: string, zone: string): number | null {
    const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(value);
    if (!m) return null;
    const [y, mo, d, h, min] = m.slice(1).map(Number) as [number, number, number, number, number];
    return zonedTime(y, mo, d, h, min, zone);
}
