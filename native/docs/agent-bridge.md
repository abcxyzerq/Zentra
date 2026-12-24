# Agent bridge

Zentra includes an optional local MCP server so a coding agent can inspect charts, write and test scripts, run backtests, and profile app performance. It is off by default. No tool can place, modify, or close orders, start a live strategy, or open the Trade panel.

## Turn it on

Open **Settings**, go to **Advanced > Agents**, and switch on **Allow agents**. An **Agents** button appears at the foot of the left toolbar: it stays dim while idle and lights up for 10 seconds after each call. Click it to view the connect command, the last 20 calls, or **Reset token**.

The server listens on `127.0.0.1:18769` (override with `ZENTRA_AGENT_PORT`) and runs only while **Allow agents** is on. Turning it off cancels pending calls and closes the port.

## Connect

```sh
claude mcp add --transport http zentra http://127.0.0.1:18769/mcp --header "Authorization: Bearer <token>"
```

Click the **Agents** button and press **Copy** to get this command with your token already filled in. The token is 32 random hex bytes stored in `agent-token` inside Zentra's data folder. **Reset token** generates a new one and disconnects any active agent. Requests with an `Origin` header, a `Host` other than `127.0.0.1` or `localhost`, or an invalid token are rejected.

## Limits

- Accepts `POST /mcp` only, with a 4 MiB body limit.
- Default timeout is 30 s (`perf_sample` adds `durationMs`; `backtest` and `backtest_sweep` allow up to 600 s).
- Mutating calls run sequentially in arrival order.
- User scripts are never overwritten or deleted: calling `save_script` on a user script creates a copy named `"<name> (agent)"`.
- Each connection gets its own session on `initialize` (the `Mcp-Session-Id` header). A script belongs to the session that created it: other agents can read and backtest it, but `save_script` gives them a copy and `delete_script` refuses. Scripts created before sessions existed stay editable by every agent.

## Tools

Tools that target a chart accept optional `tab` and `cell` IDs and default to the active tab and focused chart. All tools return JSON text except `screenshot`, which returns a PNG image.

### `get_state`

List open tabs, their layouts and charts (symbol, timeframe, indicators, drawing count), theme, MT5 connection status, and window state.

No parameters.

### `inspect_chart`

Describe what a chart is currently drawing: panes, series, and overlays.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.

### `screenshot`

Capture a chart as a PNG, or pass `whole: true` to capture the entire tab layout. The tab must be in front and nothing you opened may cover the charts. The picture is what is on screen there: legend, indicators, drawings, and any position and order lines.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `whole` (boolean): Capture the whole layout instead of one chart.

### `get_bars`

Read price bars from the data provider for the chart's symbol and timeframe (or any `symbol`/`timeframe` you pass, without changing the chart).

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `symbol` (string): Symbol to read. Defaults to the chart's symbol.
- `timeframe` (string): Timeframe to read, such as `15`, `60`, or `1D`. Defaults to the chart's timeframe.
- `from` (number): Start time in provider format.
- `to` (number): End time in provider format.
- `limit` (integer): Bar count (default `500`, max `20000`).

### `get_logs`

Read the errors the app showed since agents were allowed (the last 200). Script errors are in `inspect_chart`.

- `since` (number): Only entries at or after this epoch ms.
- `level` (string): Filter by log level.

### `set_symbol`

Change a chart's symbol (saved with the layout).

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `symbol` (string, required)

### `set_timeframe`

Change a chart's timeframe (for example `"15"`, `"60"`, `"1D"`).

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `timeframe` (string, required)

### `set_layout`

Change a tab's chart layout by ID (such as `"1"`, `"2x1"`, or `"2x2"`).

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `layout` (string, required)

### `set_active_cell`

Focus a chart within a tab.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.

### `maximize_cell`

Maximize a chart within its tab, or restore the layout with `restore: true`.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `restore` (boolean)

### `set_active_tab`

Switch to a tab by ID.

- `id` (string, required): Tab ID from `get_state`.

### `list_indicator_types`

List built-in indicator types and saved scripts accepted by `add_indicator`.

No parameters.

### `add_indicator`

Add an indicator to a chart. Focuses the target chart first and returns the new indicator's ID and input schema.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `type` (string, required)
- `inputs` (object): Input values by key.

### `update_indicator`

Update an indicator's input values.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `id` (string, required)
- `inputs` (object, required): Input values by key.

### `remove_indicator`

Remove an indicator from a chart.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `id` (string, required)

### `add_drawing`

Add a drawing using `{ time, price }` anchor points (`time` in epoch ms) and an optional partial `style` object. Returns the new drawing ID.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `type` (string, required): Drawing type, such as `trendline`, `hline`, `vline`, `rect`.
- `points` (array, required)
- `style` (object)

### `remove_drawing`

Remove a drawing by ID.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `id` (string, required)

### `list_drawings`

List all drawings on a chart (`id`, `type`, anchors, `style`).

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.

### `toggle_panel`

Open or close a right-sidebar panel by ID (see `get_state`). Requests for the Trade panel are rejected.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `id` (string, required)
- `open` (boolean): Omit to toggle.

### `list_scripts`

List saved scripts with `id`, `name`, `kind` (`indicator` or `strategy`), `author` (`user` or `agent`), `mine` (whether this connection can update or delete it), and last-saved timestamp.

No parameters.

### `read_script`

Read a saved script's name, kind, and source code.

- `id` (string, required): Script ID from `list_scripts`.

### `save_script`

Create or update a script. Omit `id` to create a new script. Passing the ID of a script this connection does not own (a user script, another agent's script, or one with unsaved user edits) creates a copy named `"<name> (agent)"` instead of overwriting the original. Returns the script ID, kind, and syntax check result.

- `id` (string): Script ID from `list_scripts`.
- `name` (string)
- `source` (string, required)

### `save_preset`

Save a named preset of a strategy. It shows in the Backtest panel's preset menu for that strategy, where the user applies it in one click. A preset with the same name on that strategy is replaced. The panel applies the inputs; `properties` are stored but not applied.

- `id` (string, required): Strategy ID from `list_scripts`.
- `name` (string, required)
- `inputs` (object, required): Input values by key.
- `properties` (object): Strategy property values by key, such as `order_size`, `order_size_type`, and `leverage`. Without them, applying the preset keeps the current properties.
- `score` (object): The run the preset came from: `symbol`, `timeframe`, `netPct`, `profitFactor`, `drawdownPct`, and `trades`. `netPct` and `drawdownPct` are percentages of the starting capital (`12.5` means 12.5%).

### `delete_preset`

Delete a strategy's preset by name. Returns the names of the presets left.

- `id` (string, required): Strategy ID from `list_scripts`.
- `name` (string, required)

### `delete_script`

Delete a saved script. Only scripts this connection owns (`mine` in `list_scripts`) can be deleted.

- `id` (string, required): Script ID from `list_scripts`.

### `run_script`

Add a saved script to a chart, or rerun its saved code if already attached. Returns any error, execution time in ms, and the indicator summary. A strategy goes on the Strategies canvas, stopped.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `id` (string, required): Script ID from `list_scripts`.

### `backtest`

Run a headless backtest for a strategy over real bars without touching the chart. Pass either a saved script `id` or unsaved `source` (not both). Uses the target chart's symbol, timeframe, loaded range, inputs, and strategy properties by default.

- `tab` (string): Tab ID from `get_state`. Defaults to the active tab.
- `cell` (string): Chart ID within the tab. Defaults to the focused chart.
- `id` (string): Saved script ID from `list_scripts`.
- `source` (string): Unsaved strategy source.
- `symbol` (string)
- `timeframe` (string)
- `from` (number): Range start in epoch ms.
- `to` (number): Range end in epoch ms.
- `inputs` (object): Input overrides by key.
- `properties` (object): Strategy property overrides (`initial_capital`, `order_size`, `order_size_type`, `pyramiding`, `leverage`, `spread_type`, `spread`, `commission`, `commission_type`, `slippage`).
- `trades` (boolean): Include up to 1000 individual trades.

### `backtest_sweep`

Backtest a strategy over every combination of the given input values and rank the runs. It runs on a pool of worker threads, with the same thread share, duty cycle, and efficiency mode as a sweep started in the Backtest panel. The strategy, market, range, inputs, and properties work as in `backtest`; `inputs` sets the values the axes do not vary. Returns the number of combinations tested, the number of workers used, the top runs with their inputs and figures, and the best run's statistics.

- `tab`, `cell`, `id`, `source`, `symbol`, `timeframe`, `from`, `to`, `inputs`, `properties`: As in `backtest`.
- `axes` (array, required): The inputs to vary. `{ "key": "fast", "from": 3, "to": 20, "step": 1 }` for a number input, or `{ "key": "mode", "values": ["a", "b"] }` for any input.
- `rankBy` (string): `net` (default), `profitFactor`, `winRate`, or `drawdown`.
- `top` (integer): Runs to return, `1` to `100`. Defaults to `10`.
- `split` (number): Out-of-sample split time in epoch ms, inside the range. Runs rank by the trades before it, and each run also reports the trades after it.

### `perf_sample`

Sample app performance over `durationMs` (1000 to 60000 ms): interface rebuilds/sec (total and per tab), script runs, active animations, and process-tree CPU %. `longFrames` is always empty and `heapMB` is null in this app. Read-only. A minimized window is throttled.

- `durationMs` (integer, required): Sample window in ms (`1000` to `60000`).
