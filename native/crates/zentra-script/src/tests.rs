//! Tests that call the bundle's own functions inside V8, ported from
//! `desktop-script-runtime`, `-script-comparison` and `-script-lockdown`.

use serde_json::{Value, json};

use crate::Limits;
use crate::engine::Vm;

fn probe(code: &str) -> Value {
    let mut vm = Vm::new("", Limits::default()).unwrap();
    serde_json::from_str(&vm.probe(code).unwrap()).unwrap()
}

const BARS: &str = "const bars = (closes) => closes.map((c, i) => ({ time: i * 60_000, open: c, high: c + 1, low: c - 1, close: c, volume: 10 }));";

#[test]
fn computes_the_ta_helpers() {
    let out = probe(&format!(
        "(z) => {{ {BARS} const ta = z.createTa(bars([1,2,3,4,5,4,3])); const c = [1,2,3,4,5,4,3];
        return [ta.ema(c, 3), ta.highest(c, 2), ta.change([1,2,4,4,5,4,3], 2), ta.rsi(c, 2)]; }}"
    ));
    assert_eq!(out[0], json!([null, null, 2, 3, 4, 4, 3.5]));
    assert_eq!(out[1], json!([null, 2, 3, 4, 5, 5, 4]));
    assert_eq!(out[2], json!([null, null, 3, 2, 1, 0, -2]));
    assert_eq!(out[3][2], json!(100));
    assert!(out[3][6].as_f64().unwrap() < 50.0);
}

#[test]
fn marks_crosses_only_on_the_bar_where_they_happen() {
    let out = probe(&format!(
        "(z) => {{ {BARS} const ta = z.createTa(bars([0,0,0,0,0])); const a = [1,2,3,2,1];
        return [ta.crossover(a, 2.5), ta.crossunder(a, 2.5), z.createTa(bars([0,0,0])).crossover([1,2,1], 2)]; }}"
    ));
    assert_eq!(out, json!([[false, false, true, false, false], [false, false, false, true, false], [false, false, false]]));
}

#[test]
fn keeps_rolling_ta_helpers_accurate_across_null_gaps() {
    let out = probe(&format!(
        "(z) => {{ {BARS} const s = [1,2,null,4,6,8,2]; const ta = z.createTa(bars([1,2,3,4,6,8,2]));
        return [ta.sma(s, 2), ta.highest(s, 2), ta.lowest(s, 2), ta.wma(s, 2), ta.stdev(s, 2)]; }}"
    ));
    assert_eq!(out[0], json!([null, 1.5, null, null, 5, 7, 5]));
    assert_eq!(out[1], json!([null, 2, null, null, 6, 8, 8]));
    assert_eq!(out[2], json!([null, 1, null, null, 4, 6, 2]));
    assert_eq!(out[3], json!([null, 5.0 / 3.0, null, null, 16.0 / 3.0, 22.0 / 3.0, 4]));
    assert_eq!(out[4], json!([null, 0.5, null, null, 1, 1, 3]));
}

#[test]
fn loads_each_symbol_input_once_and_picks_the_usual_pair() {
    let out = probe(
        "async (z) => {
            const asked = [];
            const got = await z.loadComparisons(['', 'XAGUSD'], 'NAS100.r', async (s) => { asked.push(s); return []; });
            return [
                z.comparisonKeys([{ key: 'cmp', type: 'symbol', defval: '' }], {}),
                asked.sort(), got[''].symbol, z.comparisonTag(got),
                await z.loadComparisons([''], 'BTCUSDT', async () => []),
                await z.loadComparisons([''], 'USDJPY', async () => []),
            ];
        }",
    );
    assert_eq!(out, json!([[""], ["SP500.r", "XAGUSD"], "SP500.r", "|=SP500.r,XAGUSD=XAGUSD", { "": { "symbol": "ETHUSDT", "bars": [] } }, {}]));
}

#[test]
fn lockdown_replaces_network_globals_and_skips_pinned_ones() {
    let out = probe(
        "(z) => {
            const names = ['fetch','XMLHttpRequest','WebSocket','EventSource','BroadcastChannel','indexedDB','caches','importScripts','Worker','SharedWorker','WebTransport','RTCPeerConnection'];
            const fake = { postMessage: () => {}, onmessage: null };
            for (const n of names) fake[n] = () => n;
            z.lockDownScope(fake);
            const locked = names.every((n) => { const d = Object.getOwnPropertyDescriptor(fake, n); return fake[n] === undefined && d.writable === false && d.configurable === false; });
            const pinned = { WebSocket: class {} };
            Object.defineProperty(pinned, 'fetch', { value: 'pinned', writable: false, configurable: false });
            z.lockDownScope(pinned);
            return [locked, typeof fake.postMessage, pinned.fetch, pinned.WebSocket === undefined, names.filter((n) => globalThis[n] !== undefined)];
        }",
    );
    assert_eq!(out, json!([true, "function", "pinned", true, []]));
}
