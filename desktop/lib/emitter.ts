/** Listeners for one kind of change: `on` adds one and returns its remover, `emit` calls them all. */
export interface Emitter<A extends unknown[] = []> {
    on(cb: (...args: A) => void): () => void;
    emit(...args: A): void;
}

export function createEmitter<A extends unknown[] = []>(): Emitter<A> {
    const listeners = new Set<(...args: A) => void>();
    return {
        on(cb) {
            listeners.add(cb);
            return () => {
                listeners.delete(cb);
            };
        },
        // A copy: a listener may remove itself, or add another, while it runs.
        emit(...args) {
            for (const cb of [...listeners]) cb(...args);
        },
    };
}
