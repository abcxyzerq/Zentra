// The same work as `cargo run --release -p zentra-script --example bench`, in Node.js.
// node native/scripts/bench-node.mjs <bars file the example wrote>
import { readFileSync } from 'node:fs';

const root = new URL('../../', import.meta.url);
const runtime = readFileSync(new URL('native/crates/zentra-script/js/runtime.generated.js', root), 'utf8');
const source = readFileSync(new URL('desktop/docs/examples/sweep-ifvg-fvg.js', root), 'utf8');
const host = new Function(`${runtime}\nreturn zentraHost;`)();
const bars = JSON.parse(readFileSync(process.argv[2], 'utf8')).map(([time, open, high, low, close, volume]) => ({ time, open, high, low, close, volume }));
const run = (fn, prepared, inputs) => host.runPreparedScript(fn, prepared, inputs, { headless: true });
const ms = (from) => performance.now() - from;

let start = performance.now();
const fn = host.compileScript(source);
const prepared = host.prepareBars(bars);
run(fn, prepared, {});
console.log(`first run (compile, prepare bars): ${ms(start).toFixed(1)} ms`);

for (let i = 0; i < 20; i += 1) run(fn, prepared, {});
start = performance.now();
for (let i = 0; i < 50; i += 1) run(fn, prepared, {});
console.log(`following runs: ${(ms(start) / 50).toFixed(2)} ms each`);

start = performance.now();
let entries = 0;
for (let i = 0; i < 200; i += 1) {
    const out = run(fn, prepared, { pivot: 2 + (i % 20), rr: 1 + Math.floor(i / 20) });
    entries += out.target.signal.filter((v) => v).length;
}
console.log(`sweep of 200: ${ms(start).toFixed(0)} ms (${entries} entries)`);
