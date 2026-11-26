// Small settings kept in the webview's own storage. Every read is untrusted (an older build, a
// hand edit): callers check the shape they get back.

/** The value stored under `key`, or null when there is none or it cannot be read. */
export function readJson(key: string): unknown {
    try {
        return JSON.parse(localStorage.getItem(key) ?? 'null') as unknown;
    } catch {
        return null;
    }
}

/** Store `value` under `key`. Blocked storage keeps it only until the app closes. */
export function writeJson(key: string, value: unknown): void {
    try {
        localStorage.setItem(key, JSON.stringify(value));
    } catch {
        // storage blocked
    }
}
