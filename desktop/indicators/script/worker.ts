// Runs indicator scripts off the main thread, so a slow or endless script cannot freeze the app:
// the engine terminates this worker when a run overstays its time.
import type { InputValue, OHLCV } from '../../../src/plugin';
import { runScript } from './runtime';

export interface ScriptRequest {
    id: number;
    source: string;
    bars: OHLCV[];
    inputs: Record<string, InputValue>;
    tolerant: boolean;
}

self.onmessage = (event: MessageEvent<ScriptRequest>) => {
    const { id, source, bars, inputs, tolerant } = event.data;
    try {
        self.postMessage({ id, result: runScript(source, bars, inputs, tolerant) });
    } catch (err) {
        self.postMessage({ id, error: err instanceof Error ? err.message : String(err) });
    }
};
