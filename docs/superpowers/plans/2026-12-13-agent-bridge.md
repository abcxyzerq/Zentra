# Agent Bridge Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lock trading on the MT5 relays to Zentra's own windows, then serve an MCP endpoint
inside Zentra so agents can write, run, test, backtest and profile scripts and drive the UI,
with no trading tool.

**Architecture:** Part 1 adds an in-memory relay token: chart connections that present it may
trade, others may only read. Part 2 adds `src-tauri/src/agent.rs`, an HTTP server on
`127.0.0.1:18769` that does the MCP JSON-RPC envelope and forwards `tools/list`/`tools/call` to
the main webview over a Tauri event. The webview's `desktop/agent/` holds the tool registry and
answers through `invoke('agent_reply')`.

**Tech Stack:** Rust (tokio, tokio-tungstenite, hyper 1 + hyper-util + http-body-util,
getrandom), Tauri 2, TypeScript, vitest (jsdom).

**Spec:** `docs/superpowers/specs/2026-12-13-agent-bridge-design.md`

## Global Constraints

- Agents never trade: no tool places, closes, modifies or cancels an order, starts live, or opens the Trade panel.
- No tool takes JavaScript, screen coordinates or a free-form action id.
- Agent port: default `18769`, env `ZENTRA_AGENT_PORT`, bind `127.0.0.1` only.
- The listener runs only while **Allow agents** is on. The setting is off by default.
- Agent token: 32 random bytes as hex in `<app data>/agent-token`. Relay token: 32 random bytes as hex, in memory only, never on disk, never in `status`.
- Refuse any request with an `Origin` header (403), a `Host` other than `127.0.0.1:<port>` or `localhost:<port>` (403), or a bad bearer token (401, constant-time compare).
- HTTP: `POST /mcp` only; `GET /mcp` gives 405; other paths give 404; body cap 4 MiB.
- Per-call timeout: 30 s by default; `perf_sample` gets `durationMs` + 30 s; `backtest` gets 600 s. Cap 10 min.
- Untrusted relay trade op reply: `{"id": <client id>, "ok": false, "error": "not-allowed", "message": "trading needs Zentra"}`.
- ZentraBridge read ops = `bars symbols info snapshot deals`; trade ops = `order close cancel modify`. ZentraAlgo read ops = `bars symbols info positions`; trade ops = `target flatten`.
- Never run a `requestAnimationFrame` loop to count frames: it forces 120 Hz frames and distorts the measurement.
- Desktop shell UI text follows the surrounding `desktop/shell` code (English literals, as in `registerFavoritesSetting`). Everything in the repo is English, and never names other charting products.
- Each task ends green on its own checks. The last task runs the four-way gate (`npm run typecheck`, `npm run lint`, `npm test`, `npm run build`) plus `cargo test` in `src-tauri/`.
- Per AGENTS.md, show each commit's diff to the user and wait for approval before committing.

## Review Focus

1. **The relay token leaks into the UI or logs.** `Mt5Provider` may show or log its URL (status text, errors). Expect no token anywhere visible. Test in Task 2.
2. **The user switches tabs or closes a tab while an agent works.** Expect explicit-id calls to keep hitting the same chart, and calls to a closed tab to return `isError` "no tab <id>". Test in Task 6.
3. **The webview never replies** (a reload, or a tool that hangs). Expect a JSON-RPC timeout error and no growth of the pending map. Test in Task 4.
4. **The setting is turned off mid-call.** Expect pending calls to fail at once and the port to close. Test in Task 4.
5. **A script loops forever** in `run_script` or `backtest`. Expect the worker's existing timeout to stop it and the tool to return `isError` with that message, not a hung call. Test in Task 9.

---

## Part 1: only Zentra may trade through the MT5 relays

### Task 1: Trusted relay connections (Rust)

**Files:**
- Create: `src-tauri/src/token.rs`
- Modify: `src-tauri/src/mt5_bridge.rs`, `src-tauri/src/main.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- Produces:
  - `token::random_hex(bytes: usize) -> String` (uses `getrandom`).
  - `token::same(a: &str, b: &str) -> bool` (constant-time).
  - `mt5_bridge::Config { terminal_addr, chart_addr, read_ops: &'static [&'static str], trade_ops: &'static [&'static str], token: Arc<str> }`; `Config::from_env(token: Arc<str>)`, `Config::algo_from_env(token: Arc<str>)`.
  - `struct RelayToken(pub Arc<str>)` managed by Tauri; `#[tauri::command] fn relay_token(state: tauri::State<RelayToken>) -> String`.

- [ ] **Step 1: Write failing tests** in the `mt5_bridge.rs` test module, with a relay started on free ports and a fake terminal (reuse `terminal_relay`/`connect`):
  - `tokenless_client_reads_but_cannot_trade`: a tokenless WS client's `{"op":"deals","id":1}` reaches the terminal. Its `{"op":"order","id":2}` never reaches the terminal, and the client gets the `not-allowed` reply with `"id":2`.
  - `client_with_token_can_trade`: `ws://…/?token=<token>`, and `order` reaches the terminal.
  - `wrong_token_is_untrusted`: `?token=nope` behaves like tokenless.
  - `algo_relay_guards_target_and_flatten`: the same for `target`/`flatten` with the algo config.
  - `status_never_carries_the_token`: the status line does not contain the token string.
  - In `token.rs`: `random_hex(32)` has length 64 and two calls differ; `same("ab","ab")` is true; `same("ab","ac")` and `same("ab","abc")` are false.
- [ ] **Step 2:** Run `cargo test` in `src-tauri/`. Expected: the new tests fail.
- [ ] **Step 3: Implement.** The `State.clients` value gains `trusted: bool`. `serve_client` passes a closure to `accept_hdr_async` that runs today's origin check and also reads `token` from the request URI's query, setting `trusted` with `token::same`. `on_client_message` forwards `read_ops` for every client and `trade_ops` only for trusted ones. A trade op from an untrusted client gets the `not-allowed` reply. `status()` keeps listing `read_ops` followed by `trade_ops` under `"ops"`. In `main.rs`, make the token once with `random_hex(32)`, `.manage(RelayToken(..))`, pass it to both `Config`s, and register `relay_token`.
- [ ] **Step 4:** Run `cargo test`. Expected: all tests pass, old ones included.
- [ ] **Step 5: Commit** `src-tauri/src/token.rs src-tauri/src/mt5_bridge.rs src-tauri/src/main.rs src-tauri/Cargo.toml src-tauri/Cargo.lock` with "Let only Zentra trade through the MT5 relays".

### Task 2: Zentra passes the relay token

**Files:**
- Create: `desktop/lib/relay.ts`, `test/desktop-relay.test.ts`
- Modify: `desktop/shell/workspace.ts`, `desktop/README.md`, `CHANGELOG.md`

**Interfaces:**
- Consumes: the `relay_token` command (Task 1).
- Produces: `relayToken(): Promise<string | null>` (null when `tauri()` is undefined or the invoke fails); `relayUrl(url: string, token: string | null): string`.

- [ ] **Step 1: Write failing tests** in `test/desktop-relay.test.ts`:
  - `relayUrl('ws://127.0.0.1:18766', 'ab12')` → `'ws://127.0.0.1:18766/?token=ab12'`.
  - `relayUrl('ws://127.0.0.1:18766', null)` → `'ws://127.0.0.1:18766'`.
  - `relayToken()` resolves `null` with no `__TAURI__`, and resolves the invoked value with a stub `__TAURI__.core.invoke`.
  - Review Focus 1: a stubbed `WebSocket` captures the URL. After a `Mt5Provider` built with `relayUrl(…, 'secret')` fails to connect, no `console.*` call, and no status text from `onStatusChange`, contains `secret`.
- [ ] **Step 2:** `npx vitest run test/desktop-relay.test.ts`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement** `relay.ts`. In `installChartWindow`, `await relayToken()` once and build `new Mt5Provider({ url: relayUrl(DEFAULT_MT5_BRIDGE_URL, token) })` and the algo provider with `relayUrl(ALGO_BRIDGE_URL, token)`. If the Review Focus test shows a leak, redact the query in the provider's messages: that is the only `src/` change allowed.
- [ ] **Step 4:** Run the test. Expected: PASS.
- [ ] **Step 5: Docs.** In `desktop/README.md` Connect MetaTrader 5, add that other local apps can read from the bridge but only Zentra can trade through it. In `CHANGELOG.md` `[Unreleased]` → `### Changed`, add an entry in the house style.
- [ ] **Step 6: Real-app check.** Build (`npx tauri build --no-bundle`; close Zentra first). On a **demo** account, place and close a minimum-size order from the Trade panel, in the main window and in a pop-out. With a Node 24 WebSocket client and no token, `deals` answers and `order` gets `not-allowed`. If the pop-out cannot invoke `relay_token`, add the needed capability and record it.
- [ ] **Step 7:** Run the gate and `cargo test`. Show the diff, then commit with "Pass the relay token from Zentra's windows".

---

## Part 2: the agent bridge

### Task 3: MCP request handling (Rust, pure)

**Files:**
- Create: `src-tauri/src/agent.rs`, `src-tauri/src/agent_instructions.md`
- Modify: `src-tauri/Cargo.toml` (`hyper`, `hyper-util`, `http-body-util`, tokio `sync`)

**Interfaces:**
- Produces:
  - `pub struct HttpIn<'a> { pub method: &'a str, pub path: &'a str, pub host: Option<&'a str>, pub origin: Option<&'a str>, pub authorization: Option<&'a str>, pub body: &'a [u8] }`
  - `pub enum HttpOut { Json(u16, serde_json::Value), Empty(u16) }`
  - `pub trait Forward: Send + Sync { fn call(&self, method: &str, params: Value, timeout: Duration) -> impl Future<Output = Result<Value, String>> + Send; }`
  - `pub async fn handle(req: HttpIn<'_>, port: u16, token: &str, fwd: &impl Forward) -> HttpOut`
  - `pub fn call_timeout(method: &str, params: &Value) -> Duration`
  - `const SUPPORTED_PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"]`. The first is the default.

- [ ] **Step 1: Write failing tests** with a fake `Forward` that records calls:
  - `refuses_origin` (403), `refuses_foreign_host` (`evil.com:18769` → 403; `localhost:18769` and `127.0.0.1:18769` pass), `refuses_bad_token` (missing or wrong → 401, nothing forwarded).
  - `get_is_405`, `other_path_is_404`, `oversize_body_is_413` (4 MiB + 1).
  - `initialize_echoes_supported_version`: `"2025-06-18"` in → same out; `"1999-01-01"` → `"2025-11-25"`. Result has `capabilities.tools`, `serverInfo.name == "zentra"`, and non-empty `instructions`.
  - `notification_is_202` (no `id`), `ping_is_empty_result`, `unknown_method_is_32601`, `batch_is_32600`, `bad_json_is_32700`.
  - `tools_call_forwards`: forwarded `("tools/call", params)`, and the result is wrapped in `{"jsonrpc":"2.0","id":…,"result":…}`. A forward `Err(msg)` becomes JSON-RPC error `-32603` with `msg`.
  - `call_timeout`: default 30 s; `perf_sample` with `durationMs: 5000` gives 35 s; `backtest` gives 600 s; `perf_sample` with `durationMs: 10_000_000` is capped at 600 s.
- [ ] **Step 2:** `cargo test agent`. Expected: FAIL.
- [ ] **Step 3: Implement** `handle` and `call_timeout`. `instructions` is `include_str!("agent_instructions.md")`: 10–20 lines covering the loop (`save_script` → `run_script` → `inspect_chart`/`screenshot`/`get_logs` → fix), `backtest` loops, `perf_sample` (keep the window visible), the `tab`/`cell` ids, and that trading is not available.
- [ ] **Step 4:** `cargo test agent`. Expected: PASS.
- [ ] **Step 5: Commit** with "Add the agent bridge's MCP request handling".

### Task 4: Agent server lifecycle and Tauri commands

**Files:**
- Modify: `src-tauri/src/agent.rs`, `src-tauri/src/main.rs`

**Interfaces:**
- Consumes: `handle`, `Forward`, `call_timeout` (Task 3); `token::random_hex`, `token::same` (Task 1).
- Produces (all registered in `main.rs`, `AgentServer` managed by Tauri):
  - `agent_enable(on: bool) -> Result<u16, String>`: the bound port, or the bind error.
  - `agent_token() -> Result<String, String>`: creates the file on first call.
  - `agent_token_reset() -> Result<String, String>`.
  - `agent_reply(id: u64, result: Option<Value>, error: Option<String>)`.
  - `agent_cpu_sample() -> Option<f64>`: cumulative CPU ms of this process plus its descendants (the WebView2 processes). Windows via `windows-sys` (`GetProcessTimes`, Toolhelp snapshot for children). `None` elsewhere.
  - Event `agent://request` emitted to window `main` with payload `{ id: u64, method: String, params: Value }`.

- [ ] **Step 1: Write failing tests** against a `Pending` struct (the `Forward` impl minus Tauri emit; it takes an emit closure):
  - `reply_resolves_call`: emit captured, `reply(id, Ok(v))` → `call` returns `v`.
  - `timeout_drops_entry` (Review Focus 3): with no reply, `call` returns `Err("Zentra did not answer in time")` after the timeout (use a 50 ms timeout), and the pending map is empty.
  - `disable_fails_pending` (Review Focus 4): `fail_all("agent bridge turned off")` resolves outstanding calls with that error.
  - `server_binds_and_closes`: start on port 0 with `handle` wired, `POST /mcp` `ping` gets 200, `stop()`, then a connect is refused.
- [ ] **Step 2:** `cargo test agent`. Expected: FAIL.
- [ ] **Step 3: Implement** the hyper server, using `TcpListener` and a `tokio::sync::watch` or oneshot for shutdown. `AgentServer` holds the running handle and `Pending`. The token is read from `<app data>/agent-token` (written with mode 0600 on Unix).
- [ ] **Step 4:** `cargo test`. Expected: PASS.
- [ ] **Step 5: Commit** with "Run the agent bridge server while the user allows it".

### Task 5: Webview bridge core and log buffer

**Files:**
- Create: `desktop/agent/types.ts`, `desktop/agent/bridge.ts`, `desktop/agent/log.ts`, `test/desktop-agent-bridge.test.ts`, `test/desktop-agent-log.test.ts`
- Modify: `desktop/lib/tauri.ts` (add `event?: { listen<T>(name: string, handler: (e: { payload: T }) => void): Promise<() => void> }`)

**Interfaces:**
- Produces:
  - `types.ts`: `JsonSchema` (`{ type: 'object'; properties: Record<string, { type: 'string'|'number'|'integer'|'boolean'|'object'|'array'|'null' | readonly string[]; description?: string; enum?: readonly unknown[] }>; required?: readonly string[] }`), `ToolContent`, `ToolResult { content: ToolContent[]; isError?: boolean }`, `AgentTool { name; description; inputSchema: JsonSchema; mutates?: boolean; run(params: Record<string, unknown>, env: ToolEnv): Promise<unknown> }`, `ToolEnv` (filled by later tasks: `tabs(): TabEntry[]`, `front(): TabEntry | undefined`, `selectTab(id: string): boolean`, `scripts: ScriptStore`, `log: AgentLog`, `specOf?: SpecLookup`, `cpuMs(): Promise<number | null>`, `recordCall(name: string): void`), `TabEntry { id: string; workspace: VelaWorkspace }`.
  - `bridge.ts`: `validateParams(schema: JsonSchema, params: unknown): string | null`; `handleRequest(tools: readonly AgentTool[], env: ToolEnv, method: string, params: unknown): Promise<unknown>`; `installAgentBridge(tools: readonly AgentTool[], env: ToolEnv): () => void`.
  - `log.ts`: `createAgentLog(limit?: number /* 200 */): AgentLog` with `start(): () => void` and `entries(opts?: { since?: number; level?: 'error' | 'warn' }): LogEntry[]`; `LogEntry { at: number; level: 'error' | 'warn'; message: string }`.

- [ ] **Step 1: Write failing tests**:
  - `tools/list` returns `{ tools: [{ name, description, inputSchema }] }` without `run`.
  - `validateParams`: missing required → `"missing required parameter: symbol"`; wrong type → `"parameter limit must be integer"`; unknown keys are ignored.
  - `tools/call` for an unknown name → throws `"unknown tool: x"` (becomes a JSON-RPC error). A failed validation or a thrown error → `{ content: [{ type: 'text', text: message }], isError: true }`. A plain value → `{ content: [{ type: 'text', text: JSON.stringify(value) }] }`. A value that already has `content` passes through.
  - Mutating tools run one at a time: two `mutates: true` calls whose first awaits a deferred promise finish in call order. A non-mutating call is not blocked behind them.
  - `installAgentBridge` with a stub `__TAURI__` (`event.listen` and `core.invoke`) replies through `agent_reply` with `{ id, result }` or `{ id, error }`. With no `__TAURI__`, it is a no-op returning a function.
  - Log: `console.error('a')`, a `window` `error` event and an `unhandledrejection` are captured. The buffer keeps the last 200. `entries({ level: 'error' })` filters. The stop function restores `console.error`/`console.warn`.
- [ ] **Step 2:** `npx vitest run test/desktop-agent-bridge.test.ts test/desktop-agent-log.test.ts`. Expected: FAIL.
- [ ] **Step 3: Implement.** Every `tools/call` also calls `env.recordCall(name)`.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5: Commit** with "Add the webview side of the agent bridge".

### Task 6: Tabs, target resolution and the read tools

**Files:**
- Create: `desktop/agent/target.ts`, `desktop/agent/tools-read.ts`, `test/desktop-agent-read.test.ts`
- Modify: `desktop/shell/tabs.ts` (extend `Tabs`)

**Interfaces:**
- Consumes: `AgentTool`, `ToolEnv`, `TabEntry` (Task 5).
- Produces:
  - `Tabs.entries(): Array<{ id: string; workspace: VelaWorkspace }>` and `Tabs.select(id: string): boolean`.
  - `resolveTarget(env: ToolEnv, params: { tab?: unknown; cell?: unknown }): { tab: string; cell: string; workspace: VelaWorkspace; chart: Vela }`, which throws `"no tab <id>"` or `"no cell <cell> in tab <tab>"`.
  - `TARGET_PROPS` (the shared `tab`/`cell` schema properties).
  - `readTools: AgentTool[]`: `get_state`, `inspect_chart`, `screenshot`, `get_bars`, `get_logs`.

- [ ] **Step 1: Write failing tests** with a fake env holding two fake tabs, each with a minimal workspace stub (`cells()`, `cell(id)`, `active`, `getState()`, `screenshot()`, cell `chart` with `inspect()`, `market`, `renderer.screenshot()`, `data`):
  - `get_state` lists both tabs with `id`, `front`, and `name` (the tab's active chart as `"<symbol> · <timeframe>"`; tabs have no name of their own). Each tab has `layout`, `cells[{ id, symbol, timeframe, indicators[{ id, name, inputs }], drawings }]`, `active`, `maximized`, plus `theme`, `mt5`, `window: { visible, focused }`.
  - Review Focus 2: `inspect_chart {tab: 'b', cell: 'c1'}` hits tab b even when tab a is in front. A removed tab gives `isError` `"no tab b"`. Every result carries `tab` and `cell`.
  - `screenshot` returns `{ type: 'image', mimeType: 'image/png', data }` with the `data:` prefix stripped. `whole: true` uses `workspace.screenshot()`. A null shot gives `isError` `"nothing to capture"`.
  - `get_bars`: `limit` defaults to 500 and is clamped to 20 000. Passes `from`/`to` to the provider resolved through `chart.data.resolve(symbol)`. An unknown symbol gives `isError` `"No data provider serves X."`.
  - `get_logs` passes `since`/`level` through.
- [ ] **Step 2:** `npx vitest run test/desktop-agent-read.test.ts`. Expected: FAIL.
- [ ] **Step 3: Implement.** `Tabs.entries` returns tabs in tab-strip order. `select` brings one to front. `window.visible` is `document.visibilityState === 'visible'`.
- [ ] **Step 4:** Run the test. Expected: PASS.
- [ ] **Step 5: Commit** with "Add the agent bridge's read tools".

### Task 7: UI control tools

**Files:**
- Create: `desktop/agent/tools-ui.ts`, `test/desktop-agent-ui.test.ts`

**Interfaces:**
- Consumes: `resolveTarget`, `TARGET_PROPS` (Task 6).
- Produces `uiTools: AgentTool[]` (all `mutates: true` except the `list_*` tools): `set_symbol`, `set_timeframe`, `set_layout`, `set_active_cell`, `maximize_cell`, `set_active_tab`, `list_indicator_types`, `add_indicator`, `update_indicator`, `remove_indicator`, `add_drawing`, `remove_drawing`, `list_drawings`, `toggle_panel`.
- `TRADE_PANEL_IDS: readonly string[]`: the Trade panel's id(s), read from `desktop/trading/trade-panel.ts` (export the id constant there if it is not exported).

- [ ] **Step 1: Write failing tests**:
  - `set_symbol`/`set_timeframe` call the same path the symbol picker and timeframe menu use (find it in `src/widget`; the test asserts on that call), and return the new market.
  - `add_indicator {type, inputs}` goes through `workspace.context()` `addIndicator` on the resolved cell and returns the new indicator id. An unknown type gives `isError` naming the type.
  - `add_drawing {type, points, style}` calls `chart.drawings.add(type, init)` and returns the id. `remove_drawing` calls `remove`.
  - `toggle_panel` with a Trade panel id gives `isError` `"the Trade panel is not available to agents"`, and nothing is toggled.
  - `set_active_tab` with an unknown id gives `isError`.
- [ ] **Step 2:** Run the test. Expected: FAIL.
- [ ] **Step 3: Implement.** To act on a non-active cell through the widget context, call `setActiveCell(cell)` first, and say so in the tool description. `add_drawing`'s `points`/`style` follow `AddInit` and `SerializedDrawing` (`src/core/drawings`).
- [ ] **Step 4:** Run the test. Expected: PASS.
- [ ] **Step 5: Commit** with "Add the agent bridge's UI tools".

### Task 8: Script authorship and script tools

**Files:**
- Create: `desktop/agent/tools-scripts.ts`, `test/desktop-agent-scripts.test.ts`
- Modify: `desktop/shell/script-store.ts`, `test/desktop-script-store.test.ts`

**Interfaces:**
- Consumes: `resolveTarget` (Task 6); `runOnChart` (`desktop/shell/script-library.ts`); `compileScript`, `ScriptError` (`desktop/indicators/script/runtime.ts`); `isStrategy`.
- Produces:
  - `SavedScript.author?: 'agent'` (absent means user). `save(script: SavedScript, by: 'user' | 'agent' = 'user')` stores `author: 'agent'` only when `by === 'agent'`, so every existing Script-panel call saves as the user.
  - `scriptTools: AgentTool[]`: `list_scripts`, `read_script`, `save_script` (mutates), `delete_script` (mutates), `run_script` (mutates).

- [ ] **Step 1: Write failing tests**:
  - Store: `save(s, 'agent')` then `save({...s, source: 'x'})` leaves no `author` (the user took it over). Old scripts load with no `author`.
  - `save_script` with no `id` creates an agent script. With an agent script's `id`, it updates in place. With a user script's `id`, it saves a copy named `"<name> (agent)"`, returns the new id, and leaves the original unchanged. With an agent script that has a draft (`setDraft`), it copies too, and the draft survives.
  - `save_script` returns `{ id, kind: 'indicator' | 'strategy', syntax: { ok: true } }`, or `{ ok: false, message, line? }` from `compileScript`'s `ScriptError`.
  - `delete_script` on a user script gives `isError` `"only scripts an agent wrote can be deleted"`. On an agent script, it removes it.
  - `run_script` returns `{ tab, cell, error: { message, line? } | null, ms, indicator }`. `indicator` is that script's entry from `chart.inspect().indicators`.
  - `list_scripts` gives `{ id, name, kind, author: 'user' | 'agent', updatedAt }`.
- [ ] **Step 2:** Run the tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests plus `test/desktop-script-store.test.ts`. Expected: PASS.
- [ ] **Step 5: Commit** with "Add the agent bridge's script tools".

### Task 9: Shared backtest runner and the backtest tool

Refactor first. Steps 1–4 move the Backtest panel onto a shared function with no behavior
change, and commit that on its own. Steps 5–8 add the tool.

**Files:**
- Create: `desktop/algo/run-backtest.ts`, `desktop/agent/tools-backtest.ts`, `test/desktop-algo-run-backtest.test.ts`, `test/desktop-agent-backtest.test.ts`
- Modify: `desktop/shell/backtest-panel.ts`

**Interfaces:**
- Produces:
  - `interface BarCache { key: string; at: number; list: OHLCV[] }`
  - `backtestStrategy(opts: { source: string; data: DataControl; symbol: string; timeframe: string; from: number; to: number; inputs: Record<string, InputValue>; propValues: Record<string, InputValue>; runner: ReturnType<typeof createScriptRunner>; specOf?: SpecLookup; cache?: { current: BarCache | null } }): Promise<{ result: BacktestResult; props: StrategyProps; report: BacktestReport; bars: number; first: number }>`. It throws today's messages verbatim (`No data provider serves …`, `No … bars between …`, `… is not a strategy: it never calls target().`).
  - `backtestTools: AgentTool[]`: `backtest`.

- [ ] **Step 1: Write a failing test** for `backtestStrategy` with fixed bars from a fake provider and a strategy source from an existing algo test. Its `report` equals `backtestReport(runBacktest(...))` computed directly. A second call with the same key reuses `cache` (provider called once). A non-strategy throws the "not a strategy" message.
- [ ] **Step 2:** Run it. Expected: FAIL.
- [ ] **Step 3:** Implement it, moving the body out of `backtest-panel.ts` (`WARM_UP_BARS`, `BARS_FRESH_MS` move with it). The panel calls it and keeps its status text and rendering.
- [ ] **Step 4:** Run the gate's `npm test` and check the Backtest panel in the browser preview (`desktop:web:dev`): the same strategy and range give the same tiles as before the refactor. Show the diff, then commit "Share the backtest runner between the panel and other callers".
- [ ] **Step 5: Write failing tool tests**: `backtest {id}` uses the active chart's symbol/timeframe and a default range of the chart's loaded span. `source` runs unsaved code. `trades: true` includes at most 1 000 trades, and the list is otherwise omitted. `inputs`/`properties` override. Review Focus 5: a runner that rejects with the worker's timeout message gives `isError` with that message.
- [ ] **Step 6:** Run. Expected: FAIL.
- [ ] **Step 7:** Implement. The tool keeps its own `cache` and runner per bridge. `specOf` comes from `env.specOf`.
- [ ] **Step 8:** Run. Expected: PASS. Commit "Add the agent bridge's backtest tool".

### Task 10: Performance sampling

**Files:**
- Create: `desktop/agent/perf.ts`, `test/desktop-agent-perf.test.ts`
- Modify: `desktop/indicators/script/engine.ts` (run stats hook)

**Interfaces:**
- Produces:
  - `engine.ts`: `startRunStats(): () => Map<string, { name: string; runs: number; ms: number }>`. Keyed by indicator instance id, recorded only between start and stop.
  - `perf.ts`: `samplePerf(durationMs: number, env: ToolEnv): Promise<PerfReport>` and `perfTools: AgentTool[]` (`perf_sample`, `durationMs` 1 000–60 000).
  - `PerfReport { durationMs; window: { visible: boolean; focused: boolean; note?: string }; repaintsPerSecond: { total: number; byTab: Record<string, number> }; longFrames: Array<{ source: string; fn: string; count: number; totalBlockingMs: number; worstMs: number }>; scripts: Array<{ id: string; name: string; runs: number; ms: number }>; heapMB: number | null; animations: number; cpuPercent: number | null }`

- [ ] **Step 1: Write failing tests** with fake timers and stubs:
  - During the sample, `CanvasRenderingContext2D.prototype.clearRect` and WebGL `clear` are wrapped and counted per canvas. After it, both are restored (identity check). Canvases group by the tab whose host contains them (`.vd-stage-host`).
  - `long-animation-frame` entries (stubbed `PerformanceObserver`) group by `scripts[].sourceURL` + `invoker`, summing `blockingDuration`. The observer is disconnected after.
  - `cpuPercent` = (cpu end − cpu start) / wall ms × 100 from two `env.cpuMs()` reads, or `null` when either is null.
  - A hidden document sets `window.note` to `"window hidden: frame numbers are throttled and not real"`.
  - No `requestAnimationFrame` call is made (spy).
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement. `heapMB` reads `performance.memory?.usedJSHeapSize`. `animations` is `document.getAnimations().length`.
- [ ] **Step 4:** Run. Expected: PASS. Commit "Add the agent bridge's performance sampling".

### Task 11: Settings, Agent chip, wiring, allowlist, docs

**Files:**
- Create: `desktop/agent/index.ts`, `desktop/agent/chip.ts`, `desktop/docs/agent-bridge.md`, `test/desktop-agent-tools.test.ts`
- Modify: `desktop/app.ts`, `desktop/README.md`, `CHANGELOG.md`

**Interfaces:**
- Consumes: everything above.
- Produces: `installAgents(opts: { tabs: () => Tabs | undefined; scripts: ScriptStore; specOf?: SpecLookup; titlebar: HTMLElement }): void`, called from `desktop/app.ts` after `installTabs`.
- `AGENT_TOOLS: readonly AgentTool[]` = read + ui + scripts + backtest + perf.

- [ ] **Step 1: Write the failing allowlist test**: the sorted `AGENT_TOOLS` names equal exactly `add_drawing add_indicator backtest delete_script get_bars get_logs get_state inspect_chart list_drawings list_indicator_types list_scripts maximize_cell perf_sample read_script remove_drawing remove_indicator run_script save_script screenshot set_active_cell set_active_tab set_layout set_symbol set_timeframe toggle_panel update_indicator`. No name matches `/order|trade|close|cancel|modify|live|flatten|eval|click/`.
- [ ] **Step 2:** Run it. Expected: FAIL.
- [ ] **Step 3: Implement** `installAgents`:
  - A settings section `desktop.agents` ("Agents", placement `advanced`) with one `toggle` row, **Allow agents**, persisted with `readJson`/`writeJson` under `zentra.agents.enabled`. Toggling calls `agent_enable`, and its error shows as a toast.
  - While enabled, the bridge and the log buffer run, and an **Agent** chip sits in the titlebar: dim when idle, lit while a call ran in the last 10 s. Clicking the chip opens a popover with the connect command (port and token filled in) and a Copy button, **Reset token**, and the last 20 calls (tool and time). There is no button row kind in host settings, so these live on the chip. _(Builder's call, recorded here.)_
- [ ] **Step 4:** Run the test. Expected: PASS.
- [ ] **Step 5: Docs.** `desktop/docs/agent-bridge.md` holds each tool's name, params and result shape, copied from the schemas. `desktop/README.md` gets an **Agents** section: turning it on, the connect command, what agents can and cannot do, resetting the token. `CHANGELOG.md` `[Unreleased]` → `### Added` gets one entry in the house style.
- [ ] **Step 6:** Run the full gate (`npm run typecheck`, `npm run lint`, `npm test`, `npm run build`) and `cargo test`. Expected: all pass. Show the diff, then commit "Let agents work with Zentra through a built-in MCP server".

### Task 12: Real-app verification

- [ ] **Step 1:** Close Zentra and run `npx tauri build --no-bundle`. Start `src-tauri/target/release/zentra.exe` normally, with no debug port.
- [ ] **Step 2:** With the setting off, `Test-NetConnection 127.0.0.1 -Port 18769` fails.
- [ ] **Step 3:** Turn on **Allow agents**. Run the chip's command (`claude mcp add --transport http zentra …`). In a Claude Code session, `tools/list` shows exactly the 26 tools.
- [ ] **Step 4:** Exercise each group: `get_state`, `screenshot` (look at it), and `set_symbol` on tab 2 while tab 1 is in front. Then `save_script` with a syntax error, fix it, `run_script`, `inspect_chart`, and confirm the plot in a screenshot. Run `backtest` twice with different inputs, and `perf_sample {durationMs: 5000}` with the window visible.
- [ ] **Step 5:** Security probes with `curl.exe`: an `Origin` header gives 403, `Host: evil.com` gives 403, a wrong token gives 401. `toggle_panel` on the Trade panel gives an error.
- [ ] **Step 6:** Turn the setting off. The port closes, and an in-flight `perf_sample {durationMs: 30000}` gets the "turned off" error.
- [ ] **Step 7:** Report what ran and what did not, then tell the user to restart Zentra normally if anything was started with other flags.
