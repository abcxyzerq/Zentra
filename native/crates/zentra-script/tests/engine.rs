//! Safety and isolation of the engine, and that the bundled runtime matches its sources.

mod common;

use std::time::Duration;

use common::*;
use serde_json::json;
use zentra_algo::script::{PreparedBars, RunOptions, ScriptResult, run_prepared};
use zentra_script::{JsScript, Limits, compiler};

#[test]
fn the_generated_runtime_matches_its_sources() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../");
    // The same list, in the same order, as `native/scripts/build-script-runtime.mjs`.
    let sources = [
        "desktop/indicators/pairs.ts",
        "desktop/indicators/script/comparison.ts",
        "desktop/indicators/script/lockdown.ts",
        "desktop/indicators/script/runtime.ts",
        "native/crates/zentra-script/js/host.js",
    ];
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for file in sources {
        for byte in std::fs::read_to_string(format!("{root}{file}")).unwrap().replace("\r\n", "\n").bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    let generated = include_str!("../js/runtime.generated.js");
    assert!(generated.contains(&format!("// sources: {hash:016x}")), "run: node native/scripts/build-script-runtime.mjs");
}

fn small() -> Limits {
    Limits { time: Duration::from_millis(1500), memory: 64 << 20 }
}

fn go(script: &JsScript) -> Result<ScriptResult, zentra_algo::script::ScriptError> {
    let data = PreparedBars::new(closes(&[1.0, 2.0, 3.0]), &Default::default());
    run_prepared(script, &data, &Default::default(), RunOptions::default())
}

fn stopped(source: &str, message: &str) {
    let script = JsScript::with_limits(source, small()).unwrap();
    let first = go(&script).unwrap_err();
    assert!(first.message.contains(message), "{source}: {first}");
    // The next run works with a new isolate.
    assert!(go(&script).unwrap_err().message.contains(message), "{source}");
}

#[test]
fn stops_an_endless_loop() {
    stopped("for (;;) {}", "ran longer than 1.5 s");
    // A microtask loop allocates: whichever limit it reaches first stops it.
    stopped("const loop = () => Promise.resolve().then(loop); loop();", "was stopped");
}

#[test]
fn survives_endless_recursion() {
    let script = JsScript::compile("const f = () => f();\nf();").unwrap();
    let err = go(&script).unwrap_err();
    assert_eq!((err.line, err.message.as_str()), (Some(1), "Maximum call stack size exceeded"));
}

#[test]
fn stops_at_the_memory_limit() {
    stopped("const all = []; for (;;) all.push(new Array(1e5).fill(1.5));", "more than 64 MB of memory");
    stopped("const all = []; for (;;) all.push(new Float64Array(1e6));", "more than 64 MB of memory");
    stopped("new Array(3e7).fill(1.5);", "more than 64 MB of memory");
    stopped("let s = []; for (let i = 0; ; i++) s.push({ i, t: 'x' + i });", "more than 64 MB of memory");
}

#[test]
fn one_huge_allocation_is_an_error() {
    for source in ["new Float64Array(1e9);", "new ArrayBuffer(2 ** 32);", "const a = new Array(4e9);", "'x'.repeat(2 ** 31);"] {
        let script = JsScript::with_limits(source, small()).unwrap();
        // `new Array(4e9)` reserves nothing and is allowed; the others are refused.
        assert_eq!(go(&script).is_err(), !source.contains("Array(4e9)"), "{source}");
    }
}

#[test]
fn a_throwing_getter_is_an_ordinary_error() {
    for source in [
        "strategy('s');\ntarget(Object.defineProperty([0], 0, { get() { throw new Error('boom'); } }));",
        "indicator('s');\nplot(close, 't', { get color() { throw new Error('boom'); } });",
        "indicator('s');\nthrow { get message() { throw 1; }, toString() { throw 2; } };",
    ] {
        let script = JsScript::compile(source).unwrap();
        assert!(go(&script).is_err(), "{source}");
    }
}

#[test]
fn a_script_sees_only_the_language() {
    let src = "plot([['fetch', 'WebSocket', 'XMLHttpRequest', 'require', 'process', 'setTimeout', 'WebAssembly', 'SharedArrayBuffer', 'Atomics', 'Worker']
        .filter((n) => typeof globalThis[n] !== 'undefined').length]);";
    assert_eq!(go(&JsScript::compile(src).unwrap()).unwrap().plots[0].values[0], Some(0.0));
    // Dynamic import has no loader: its promise is rejected and nothing is read.
    let src = "let seen = 0; import('node:fs').then(() => { seen = 1; }, () => {}); plot([seen]);";
    assert_eq!(go(&JsScript::compile(src).unwrap()).unwrap().plots[0].values[0], Some(0.0));
}

#[test]
fn a_run_leaves_nothing_for_the_next() {
    let src = "const seen = [globalThis.kept, Array.prototype.kept, Math.kept, ta.kept, close[0], RegExp.lastMatch, Function('return this')().also].map((v) => v ?? 0);
for (const write of [
    () => { globalThis.kept = 1; },
    () => { Array.prototype.kept = 1; },
    () => { Math.kept = 1; },
    () => { ta.kept = 1; },
    () => { ta.sma = null; },
    () => { close[0] = 99; },
    () => { /x/.test('x'); },
    () => { Function('this.also = 1')(); },
]) { try { write(); } catch {} }
const own = {}; own.toString = () => 'x'; own.constructor = 1; const e = new Error(); e.name = 'Mine';
plot([seen.join()  === '0,0,0,0,1,0,0' ? 1 : 0]);";
    let script = JsScript::compile(src).unwrap();
    for _ in 0..3 {
        assert_eq!(go(&script).unwrap().plots[0].values[0], Some(1.0));
    }
}

#[test]
fn follows_the_bars_it_is_given() {
    let script = compiler("plot(ta.sma(close, 2));")().unwrap();
    for bars in [vec![1.0, 3.0], vec![5.0, 7.0, 9.0], vec![1.0, 3.0]] {
        let data = PreparedBars::new(closes(&bars), &Default::default());
        let out = run_prepared(script.as_ref(), &data, &inputs(json!({})), RunOptions::default()).unwrap();
        assert_eq!(out.plots[0].values.len(), bars.len());
        assert_eq!(out.plots[0].values[1], Some((bars[0] + bars[1]) / 2.0));
    }
}

#[test]
fn scripts_on_one_thread_drop_in_any_order_and_threads_work() {
    let a = JsScript::compile("plot(1);").unwrap();
    let b = JsScript::compile("plot(2);").unwrap();
    drop(a);
    assert_eq!(go(&b).unwrap().plots[0].values[0], Some(2.0));
    let make = compiler("plot(3);");
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let data = PreparedBars::new(closes(&[1.0]), &Default::default());
                let script = make().unwrap();
                assert!(run_prepared(script.as_ref(), &data, &Default::default(), RunOptions::default()).is_ok());
            });
        }
    });
}
