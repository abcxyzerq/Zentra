# Agent bridge: an MCP server inside Zentra — design

Date: 2026-12-13. Status: draft for approval.

## Intent

Today an AI agent (Claude Code or another) can only work against the real Zentra by restarting
it with the WebView2 remote-debugging port and driving it over CDP. That has three problems:

- It needs a restart with an environment variable, so it is never "just there".
- CDP gives every local process full control of the app, including the user's live MT5 account.
- The agent has to dig through webview internals (`Runtime.queryObjects`, module URLs) to find
  the workspace, so every session re-derives how to reach it.

The user wants a built-in, permanent channel that lets agents do real development work against
the running app, without the debug port:

1. Write indicator and strategy scripts, save them, put them on a chart.
2. Test what they wrote: read compile and runtime errors, see what the chart actually drew,
   take screenshots.
3. Run backtest loops: run a strategy over real bars, change inputs and properties, compare
   reports, repeat.
4. Find and fix performance problems that show up while they work (a slow script, a frame loop,
   CPU use), with measurements good enough to point at the cause.
5. Control the UI: symbol, timeframe, layout, indicators, drawings, panels.

**Agents must never trade.** No tool places, closes, modifies or cancels an order, and none
starts a live strategy (Start live sends real orders through ZentraAlgo).

## Goals

- Zentra serves an MCP endpoint over HTTP on `127.0.0.1` while the user has turned it on. An
  agent connects with one command:
  `claude mcp add --transport http zentra http://127.0.0.1:18769/mcp --header "Authorization: Bearer <token>"`.
  Agents that do not speak MCP can POST the same JSON-RPC with `curl`.
- The tool set covers the five jobs above (see Tools).
- The installed app works as is: no Node, no extra process, no restart.

## Non-goals

- Trading of any kind, including Start live. Paper trading in replay is simulated and stays
  allowed.
- Pop-out windows: v1 sees and controls the main window's workspace only.
- The browser preview (`npm run desktop:web:dev`): it has no Rust side, so no bridge.
- A built-in parameter optimizer. The agent loops over `backtest` itself.
- Remote access. The endpoint never listens beyond `127.0.0.1`.
- A generic "evaluate JavaScript" or "click at x,y" tool. Those would reopen everything CDP
  opens, trading included.
- Server-sent events, resumable sessions, MCP resources or prompts. Tools only.

## Anti-goals

- **An agent sends an order.** This holds even through a chain of allowed tools: no tool reaches
  the Trade panel, the bridge's `order`/`close`/`cancel`/`modify` ops, or the algo runner. Nor
  can an agent go around the bridge: only Zentra's own windows can trade through the MT5
  relays (part 1).
- **A web page drives Zentra.** A site open in the user's browser must not reach the endpoint,
  whether by a cross-site `fetch` or by DNS rebinding.
- **A port is open that the user did not turn on.** With the setting off, nothing listens.
- **An agent destroys the user's work.** It must not delete or overwrite a script the user
  wrote, or lose the user's layout without a way back.
- **The bridge slows the app.** Measurement tools run only while a sample is being taken.

## Constraints

- The real state lives in the webview (`VelaWorkspace`, the script store, the providers). Rust
  only moves requests and replies. It does not know chart semantics.
- The Rust side already runs two localhost relays with an origin check and an operation
  allowlist (`src-tauri/src/mt5_bridge.rs`). The new server follows the same conventions: env
  var to move the port, `127.0.0.1` only, refuse what is not on the list.
- The webview reaches Rust through `withGlobalTauri` (`desktop/lib/tauri.ts`). Today's app
  commands need no capability entries, and events are covered by `core:default`.
- Interface text goes through `msg()`. Run `npm run i18n:extract` after adding strings.
- A hidden window throttles frames to about 1 Hz, so frame measurements from a hidden or
  minimized window are not real. Perf results must report visibility.
- The four-way gate (`typecheck`, `lint`, `test`, `build`) plus `cargo test` for the Rust part.

## Approaches

**A. Rust serves MCP over HTTP; the webview defines and runs the tools (chosen).**
Rust runs a small HTTP server and does the JSON-RPC envelope. `tools/list` and `tools/call`
are forwarded to the webview, which owns the tool registry. The installed app needs nothing
else. Cost: one HTTP crate and a minimal hand-written MCP layer (`initialize`, `ping`,
`tools/list`, `tools/call`).

**B. A third WebSocket relay plus a Node stdio MCP server.** Reuses `tokio-tungstenite` and the
relay pattern, and the official MCP SDK handles the protocol. Rejected: it needs Node on the
user's machine, a new npm dependency, and a second process to keep in step with the app.

Also dropped: a file-based request queue (slow, cannot stream results) and a restricted CDP
proxy (CDP cannot be narrowed to a safe subset).

The user picked A.

## Design

The work lands in two parts, in this order. Part 1 is a change of its own, gated and verified
before part 2 starts.

### Part 1: only Zentra may trade through the MT5 relays

Today the chart side of both relays (`src-tauri/src/mt5_bridge.rs`) lets any local process
trade. `check_origin` accepts a connection with no `Origin` header, needs no token, and forwards
`order`, `close`, `cancel` and `modify` (ZentraBridge) and `target` and `flatten` (ZentraAlgo).
An agent with a shell could open `ws://127.0.0.1:18766` and send an order, bypassing the agent
bridge. The user chose to close that path as well.

- **Relay token.** At startup, Rust makes a random token and keeps it in memory only. It never
  goes to disk, so a process that reads the app's files cannot find it. The command
  `relay_token` returns it to Zentra's own windows.
- **Trusted connections.** A chart connection whose handshake carries the token
  (`?token=<token>` on the WebSocket URL) is trusted. Rust records this per connection in the
  handshake callback, where `check_origin` runs today.
- **Split each relay's op list.** Each `Config` gets `read_ops` and `trade_ops`:
  - ZentraBridge: read = `bars`, `symbols`, `info`, `snapshot`, `deals`; trade = `order`,
    `close`, `cancel`, `modify`.
  - ZentraAlgo: read = `bars`, `symbols`, `info`, `positions`; trade = `target`, `flatten`.

  An untrusted connection gets read ops plus the relay's own `subscribe`, `unsubscribe` and
  `status`. A trade op from an untrusted connection gets an error reply (`"trading needs
  Zentra"`) instead of a silent drop, so a local tool knows why.
- **Zentra passes the token.** The desktop shell calls `relay_token` and builds the relay URLs
  with it for `Mt5Provider` and the algo runner (`desktop/algo/runner.ts`, `ALGO_BRIDGE_URL`).
  The library's `Mt5Provider` already takes a `url`, so `src/` needs no change. Pop-out windows
  must get the token too; the builder confirms they can invoke `relay_token`.
- **What changes for users.** Local apps that read deals (the external trade journal) keep
  working unchanged. The browser preview (`npm run desktop:web:dev`) can no longer trade,
  because it cannot get the token; its charts and data keep working. `desktop/README.md`'s
  Connect MetaTrader 5 section states that only Zentra itself can trade through the bridge.
- **Tests (`cargo test`).** A tokenless connection can read but gets an error for each trade
  op, on both relays. A connection with the token can trade. A wrong token is untrusted. The
  token never appears in `status` broadcasts.
- **Real-app check.** Place and close a small order from the Trade panel in a demo account.
  Confirm that a tokenless WebSocket client gets the error for `order` and still gets `deals`.

### Part 2: the agent bridge

#### Flow

```
agent ──HTTP POST /mcp (JSON-RPC)──▶ Rust agent server ──event agent://request──▶ main webview
agent ◀────────── JSON response ──── Rust agent server ◀──invoke agent_reply────── tool runs
```

1. The agent POSTs JSON-RPC to `/mcp` with `Authorization: Bearer <token>`.
2. Rust checks the request (see Security), then answers `initialize`, `ping` and
   `notifications/initialized` itself.
3. For `tools/list` and `tools/call`, Rust stores a pending entry under a fresh id and emits
   `agent://request` `{ id, method, params }` to the `main` window.
4. The webview runs the tool and calls `invoke('agent_reply', { id, result })` or
   `{ id, error: { message } }`.
5. Rust resolves the pending entry and writes the HTTP response. When no reply arrives within
   the per-call timeout, Rust answers with a JSON-RPC error and drops the entry.

#### Rust side (`src-tauri/src/agent.rs`)

- **Lifecycle.** The listener runs only while the setting is on. The webview calls
  `agent_enable { on: bool }` at startup with the saved setting and whenever the user flips it.
  Turning it off closes the listener and fails pending calls.
- **Port.** Default `18769`; `ZENTRA_AGENT_PORT` moves it. Bind `127.0.0.1` only. When the port
  is taken, `agent_enable` returns the error, and the settings row shows it.
- **Token.** 32 random bytes as hex, generated the first time the setting is turned on, stored in
  `<app data>/agent-token`. `agent_token` returns it to the settings UI, and
  `agent_token_reset` makes a new one.
- **HTTP.** `POST /mcp` only. `GET /mcp` returns 405, which the MCP spec defines as "this server
  offers no SSE stream". Everything else returns 404. Body cap: 4 MiB.
- **MCP layer.** `initialize` returns `protocolVersion` (the client's, when supported),
  `capabilities: { tools: {} }`, `serverInfo: { name: "zentra", version }`, and `instructions`.
  `instructions` is a short guide to the tools and the write–run–read loop, so every agent
  starts with the workflow. `notifications/*` return 202 with no body. Batches are not supported.
- **Timeouts.** 30 s by default. `backtest` and `perf_sample` get the time the call asks for
  plus a margin, capped at 10 min.
- **Concurrency.** Several calls may be pending at once. The webview runs them as they come.
  Tools that change UI state are serialized in the webview (see below).

#### Webview side (`desktop/agent/`)

- `bridge.ts`: listens for `agent://request`, looks up the tool, validates params against the
  tool's JSON Schema (required fields, types; no schema library), runs it, replies. A thrown error
  becomes `{ error: { message } }`. A tool result follows MCP's content shape:
  `{ content: [{ type: 'text', text: JSON }] }`, or `{ type: 'image', data, mimeType }` for
  screenshots. A tool that fails returns `isError: true` with the message, so the agent sees and
  fixes it.
- `tools.ts`: the registry. Each tool has `name`, `description`, `inputSchema` and
  `run(params, env)`. `env` carries the workspace, the script store and the providers. Tools
  close over nothing global.
- Tools that change the UI run one at a time, each after the previous one settles.
- `log.ts`: a ring buffer of the last 200 `console.error`/`console.warn` calls, `error` events
  and `unhandledrejection`s, with timestamps. It starts when the bridge turns on.
- Wired from `desktop/app.ts` like the other modules. In the browser preview, `tauri()` is
  undefined and the bridge does nothing.

#### Tools

The main window holds several tabs, each its own `VelaWorkspace` (`desktop/shell/tabs.ts`).
Every chart tool takes an optional `tab` (a tab id from `get_state`; default: the tab in front)
and an optional `cell` (a cell id within that tab; default: its active cell). Every result
names the tab and cell it acted on, so an agent whose user switched tabs mid-task keeps
addressing the same chart. _(Builder's call, recorded here.)_

**State and inspection**

| Tool | Does |
| --- | --- |
| `get_state` | Tabs (id, name, in front), and for each tab: layout, cells (id, symbol, timeframe, indicators with ids and inputs, drawings count), active and maximized cell, theme, open panels, MT5 connection status, window visible/focused. |
| `inspect_chart` `{cell?}` | `chart.inspect()`: what each indicator generated (series, lines, boxes, labels, trades…). |
| `screenshot` `{cell?, whole?}` | PNG of one chart, or of the whole workspace, as MCP image content. |
| `get_bars` `{symbol, timeframe, from?, to?, limit?}` | Bars from the provider that serves the symbol. `limit` defaults to 500, max 20 000. |
| `get_logs` `{since?, level?}` | The log ring buffer. |

**UI control**

| Tool | Does |
| --- | --- |
| `set_symbol` `{symbol, cell?}`, `set_timeframe` `{timeframe, cell?}` | Through the same paths the UI uses, so undo and layout save behave the same. |
| `set_layout` `{layout}`, `set_active_cell` `{cell}`, `maximize_cell` `{cell \| null}` | Workspace methods. |
| `list_indicator_types` | Built-in types with their input schemas, plus saved scripts. |
| `add_indicator` `{type, inputs?, cell?}`, `update_indicator` `{id, inputs, cell?}`, `remove_indicator` `{id, cell?}` | Through `ctx.addIndicator` and the indicator handle. |
| `add_drawing` `{type, points, style?, cell?}`, `remove_drawing` `{id, cell?}`, `list_drawings` `{cell?}` | Through the drawings control. |
| `set_active_tab` `{tab}` | Brings a tab to the front. |
| `toggle_panel` `{id, open}` | Right-sidebar panels, except the Trade panel. |

No `undo`/`redo` tool: each cell's history is one timeline shared with the user, so an agent's
undo could revert the user's own edit. An agent backs out its changes with the inverse tool
(`remove_indicator`, `set_symbol` back, …). Its UI changes still record undo entries the user
can step back through. _(Builder's call, recorded here.)_

**Scripts**

| Tool | Does |
| --- | --- |
| `list_scripts` | Id, name, kind (indicator or strategy), author (`user` or `agent`), updated time. |
| `read_script` `{id}` | Source. |
| `save_script` `{id?, name, source}` | Creates or updates a script. Returns the id, indicator or strategy, and a syntax check (parses the source without running it; the error message, with line and column only when the engine reports them). Inputs and runtime errors come from `run_script`, because `input()` is only known by running. |
| `delete_script` `{id}` | Agent-authored scripts only. |
| `run_script` `{id, cell?}` | `runOnChart`. Returns the first run's error (with line when known), run time in ms, and the indicator summary from `inspect()`. |

**Backtest**

| Tool | Does |
| --- | --- |
| `backtest` `{id \| source, symbol?, timeframe?, from?, to?, inputs?, properties?, trades?}` | Loads bars (reusing the Backtest panel's bar cache), runs `runBacktest`, returns `backtestReport`'s summary. Includes the trade list only when `trades: true`, capped at 1 000. Defaults come from the active chart. Runs headless: the Backtest panel need not be open. |

**Performance**

| Tool | Does |
| --- | --- |
| `perf_sample` `{durationMs}` | Samples for `durationMs` (1–60 s), then returns: frames per second; long animation frames grouped by script source and function, with total and worst blocking time (`PerformanceObserver` type `long-animation-frame`); each script indicator's run count and run time; JS heap used (`performance.memory`); the number of running Web Animations; window visible/focused (a hidden window's numbers are flagged as not real); and the CPU share of `zentra.exe` and its WebView2 child processes over the window, from Rust via `agent_cpu_sample`. Observers exist only while a sample runs. |

#### Security

- **Off by default.** A settings row **Allow agents** (on/off), with the connect command (port
  and token filled in) behind a copy button, and **Reset token**.
- **Localhost only.** Bind `127.0.0.1`. Refuse a request whose `Host` header is not
  `127.0.0.1:<port>` or `localhost:<port>`. This blocks DNS rebinding.
- **No browsers.** Refuse any request that carries an `Origin` header. Agents send none, and
  browsers always send one on cross-site POSTs.
- **Token.** Require `Authorization: Bearer <token>` and compare in constant time. A missing or
  wrong token gets 401 and nothing else.
- **No trading, by construction.** The registry holds no trading tool. No tool takes a
  free-form action id, JavaScript, or screen coordinates. `toggle_panel` refuses the Trade
  panel. Agent scripts run in the script worker, which has no provider and no DOM. Strategy
  scripts trade only through Start live, which no tool reaches. A test asserts that the
  registry's tool names match a fixed list. Adding a tool means updating that list, so the
  change gets reviewed.
- **The user can see it.** While an agent call is running or has run in the last 10 s, the
  status bar shows an **Agent** chip. Clicking it shows the recent calls (tool name and time).

#### Protecting the user's work

- Scripts carry `author: 'user' | 'agent'` (missing means `user`). `save_script` on a user script
  saves a copy named "<name> (agent)" and returns the new id. `delete_script` refuses user
  scripts.
- A script the user saves from the Script panel becomes `author: 'user'`, even one an agent
  wrote, so the agent can no longer overwrite or delete the user's edits.
- `scriptStore.save()` drops a script's unsaved editor draft. When the target script has a
  draft, `save_script` saves a copy instead, as for a user script, so the user's typing
  survives. _(Builder's calls, recorded here.)_
- UI changes go through the paths that record undo, so the user can step back through them.

### Docs and changelog

- `desktop/README.md`: the Connect MetaTrader 5 section says only Zentra can trade through the
  bridge (part 1), and an **Agents** section covering turning it on, the connect command, what
  agents can and cannot do, and how to reset the token.
- `desktop/docs/agent-bridge.md`: the tool reference, kept in step with the registry.
- `CHANGELOG.md` under `[Unreleased]`: one Added entry for the agent bridge, and one Changed
  entry for part 1 (other local apps can still read from the bridge but no longer trade
  through it).

### Testing

- Rust unit tests (`cargo test`): Host check, Origin refusal, token check, 405/404, the JSON-RPC
  envelope (`initialize`, notification → 202, unknown method → error), a pending call timing
  out, and disable failing pending calls.
- TS unit tests: the tool-name allowlist; param validation; `save_script` copying a user script
  and a script with a draft; a Script-panel save flipping `author` to `user`; `delete_script`
  refusing a user script; tab/cell resolution when the tab in front changes; `backtest` against fixed bars matching the Backtest panel's
  result; `perf_sample` cleaning up its observers.
- Real-app check: build, turn the setting on, connect Claude Code with the printed command, and
  run each tool group once, including a script → run → fix loop and a backtest. Confirm that
  nothing listens on 18769 with the setting off.

## Left to the builder

- The HTTP crate. `hyper` 1 with `hyper-util` fits the existing tokio runtime.
- The random source for the token (`getrandom` is enough), and how to read per-process CPU on
  Windows (`windows-sys` `GetProcessTimes`, or `sysinfo`). Other platforms may return `null`
  for CPU.
- The exact `instructions` text and the tool descriptions. Keep them short and concrete.
- Where the settings row and the Agent chip sit, following the existing settings and status-bar
  patterns.
- How drawings are described in `add_drawing` (reuse the drawing tool's own point and style
  shapes).
