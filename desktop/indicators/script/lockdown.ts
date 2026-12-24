// Defense-in-depth for script Web Workers: shadow network and storage globals on the worker scope
// before user or agent scripts compile, without touching postMessage or onmessage.

const BLOCKED_GLOBALS = [
    'fetch',
    'XMLHttpRequest',
    'WebSocket',
    'EventSource',
    'BroadcastChannel',
    'indexedDB',
    'caches',
    'importScripts',
    'Worker',
    'SharedWorker',
    'WebTransport',
    'RTCPeerConnection',
] as const;

/** Replaces network and storage globals on `scope` with non-writable `undefined` properties. */
export function lockDownScope(scope: Record<string, unknown>): void {
    for (const name of BLOCKED_GLOBALS) {
        try {
            Object.defineProperty(scope, name, {
                value: undefined,
                writable: false,
                configurable: false,
            });
        } catch {
            // Host already defined a non-configurable property; leave it alone and lock the rest.
        }
    }
}
