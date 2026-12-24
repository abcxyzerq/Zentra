// Glue between the script runtime (desktop/indicators/script) and the native engine. The script
// API itself is not here. `native/scripts/build-script-runtime.mjs` bundles this file.
import { compileScript, createTa, prepareBars, runPreparedScript } from '../../../../desktop/indicators/script/runtime';
import { comparisonKeys, comparisonTag, loadComparisons } from '../../../../desktop/indicators/script/comparison';
import { lockDownScope } from '../../../../desktop/indicators/script/lockdown';

export { compileScript, comparisonKeys, comparisonTag, createTa, loadComparisons, lockDownScope, prepareBars, runPreparedScript };

const PRICES = ['open', 'high', 'low', 'close', 'volume', 'time', 'hl2', 'hlc3', 'ohlc4'];

/** Freezes every built-in, so that no run can leave anything behind for a later one. */
function harden() {
    for (const name of ['WebAssembly', 'SharedArrayBuffer', 'Atomics', 'WeakRef', 'FinalizationRegistry']) delete globalThis[name];
    // The legacy RegExp statics remember the last match of any run.
    for (const key of ['$1', '$2', '$3', '$4', '$5', '$6', '$7', '$8', '$9', '$_', 'input', '$&', 'lastMatch', '$+', 'lastParen', '$`', 'leftContext', "$'", 'rightContext']) delete RegExp[key];
    lockDownScope(globalThis);
    // A frozen data property would forbid `obj.toString = ...` on every object that inherits it.
    for (const [proto, keys] of [
        [Object.prototype, ['constructor', 'toString', 'valueOf']],
        [Error.prototype, ['constructor', 'message', 'name', 'toString']],
    ]) {
        for (const key of keys) {
            const value = proto[key];
            Object.defineProperty(proto, key, {
                configurable: false,
                enumerable: false,
                get: () => value,
                set(v) {
                    if (this !== proto) Object.defineProperty(this, key, { value: v, writable: true, enumerable: true, configurable: true });
                },
            });
        }
    }
    // Intrinsics that no global names.
    const hidden = [
        [][Symbol.iterator](),
        ''[Symbol.iterator](),
        new Map()[Symbol.iterator](),
        new Set()[Symbol.iterator](),
        'a'.matchAll(/a/g),
        function* () {},
        async function () {},
        async function* () {},
    ];
    if (typeof Intl === 'object' && Intl.Segmenter) {
        const segments = new Intl.Segmenter().segment('a');
        hidden.push(segments, segments[Symbol.iterator]());
    }
    const seen = new Set();
    const queue = [globalThis, ...hidden];
    while (queue.length) {
        const it = queue.pop();
        if ((typeof it !== 'object' && typeof it !== 'function') || it === null || seen.has(it)) continue;
        seen.add(it);
        queue.push(Object.getPrototypeOf(it));
        for (const key of Reflect.ownKeys(it)) {
            const d = Object.getOwnPropertyDescriptor(it, key);
            queue.push(d.value, d.get, d.set);
        }
        Object.freeze(it);
    }
}

/** The script's own 1-based line, read as runtime.ts reads it. */
function lineOf(err) {
    const m = /<anonymous>:(\d+):\d+/.exec(err instanceof Error ? (err.stack ?? '') : '');
    return m ? Math.max(1, Number(m[1]) - 2) : null;
}

function failure(err) {
    try {
        return { message: String(err instanceof Error ? err.message : err), line: lineOf(err) };
    } catch {
        return { message: 'The script threw a value that has no text.', line: null };
    }
}

const floats = (values) => {
    const out = new Float64Array(values.length);
    for (let i = 0; i < values.length; i += 1) out[i] = values[i] ?? NaN;
    return out;
};

const series = (values) => Array.from(values, (v) => (Number.isNaN(v) ? null : v));

/** Hardens this realm and returns the three calls the engine makes. `native` answers from the host. */
export function init(native) {
    harden();
    let script = null;
    let prepared = null;
    return Object.freeze({
        compile(source) {
            try {
                script = compileScript(source);
                return null;
            } catch (err) {
                return JSON.stringify({ message: err.message, line: err.line ?? null });
            }
        },
        prepare(time, open, high, low, close, volume) {
            const bars = new Array(time.length);
            for (let i = 0; i < bars.length; i += 1) bars[i] = { time: time[i], open: open[i], high: high[i], low: low[i], close: close[i], volume: volume[i] };
            prepared = prepareBars(bars);
            Object.freeze(prepared.ta);
        },
        run(headless) {
            let thrown = null;
            const compared = new Map();
            const run = { ...prepared };
            // Fresh arrays: a script may write into the ones it is handed.
            for (const key of PRICES) run[key] = prepared[key].slice();
            run.comparisons = {
                get(key) {
                    if (!compared.has(key)) {
                        const found = native.symbolBars(key);
                        compared.set(key, found && { symbol: found[0], open: series(found[1]), high: series(found[2]), low: series(found[3]), close: series(found[4]) });
                    }
                    return compared.get(key);
                },
            };
            const wrapped = (...args) => {
                const declare = args[3];
                // The runtime validates and declares; the host, which holds the overrides, answers.
                args[3] = (key, defval, o = {}) => {
                    declare(key, defval, o);
                    const options = Array.isArray(o.options) ? o.options.map(String) : null;
                    return JSON.parse(native.input(JSON.stringify({ key, defval, title: o.title, type: o.type, min: o.min, max: o.max, step: o.step, options, group: o.group, tooltip: o.tooltip })));
                };
                try {
                    script(...args);
                } catch (err) {
                    thrown = { err };
                    throw err;
                }
            };
            // Tolerant, so that what was declared before an error still comes back.
            const result = runPreparedScript(wrapped, run, {}, { tolerant: true, headless });
            const columns = [];
            const plots = result.plots.map(({ values, ...rest }) => {
                columns.push(floats(values));
                return rest;
            });
            const t = result.target;
            if (t) columns.push(floats(t.signal), floats(t.volume), floats(t.sl), floats(t.tp));
            const meta = { ...result, inputs: undefined, plots, target: t ? { sized: t.sized } : null, error: thrown && failure(thrown.err) };
            return [JSON.stringify(meta), ...columns];
        },
    });
}
