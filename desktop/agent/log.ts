export interface LogEntry {
    at: number;
    level: 'error' | 'warn';
    message: string;
}

export interface AgentLog {
    /** Starts capturing console errors/warnings and uncaught errors; the returned function stops it. */
    start(): () => void;
    entries(opts?: { since?: number; level?: 'error' | 'warn' }): LogEntry[];
}

const text = (v: unknown): string => (typeof v === 'string' ? v : v instanceof Error ? String(v) : safeJson(v));
const safeJson = (v: unknown): string => {
    try {
        return JSON.stringify(v) ?? String(v);
    } catch {
        return String(v);
    }
};

export function createAgentLog(limit = 200): AgentLog {
    const buf: LogEntry[] = [];
    const add = (level: LogEntry['level'], message: string): void => {
        buf.push({ at: Date.now(), level, message });
        if (buf.length > limit) buf.shift();
    };
    return {
        start() {
            const { error, warn } = console;
            console.error = (...a: unknown[]) => (add('error', a.map(text).join(' ')), error.apply(console, a));
            console.warn = (...a: unknown[]) => (add('warn', a.map(text).join(' ')), warn.apply(console, a));
            const onError = (e: ErrorEvent): void => add('error', e.message || text(e.error));
            const onReject = (e: Event): void => add('error', text((e as PromiseRejectionEvent).reason));
            window.addEventListener('error', onError);
            window.addEventListener('unhandledrejection', onReject);
            return () => {
                console.error = error;
                console.warn = warn;
                window.removeEventListener('error', onError);
                window.removeEventListener('unhandledrejection', onReject);
            };
        },
        entries: (opts = {}) =>
            buf.filter((e) => (opts.since === undefined || e.at >= opts.since) && (!opts.level || e.level === opts.level)),
    };
}
