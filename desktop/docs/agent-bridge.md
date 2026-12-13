# Agent bridge

Zentra serves a local MCP endpoint so a coding agent can write, run, test, backtest and
profile scripts, and drive the charts. It is off by default. No tool trades: none places,
closes, modifies or cancels an order, starts a live run or opens the Trade panel.

## Turn it on

Open a chart's settings, **Advanced**, **Agents**, and switch on **Allow agents**. An **Agent**
chip appears in the title bar. It is dim while idle and lit for 10 seconds after each call.
Click it for the connect command, **Reset token** and the last 20 calls.

The server listens on `127.0.0.1:18769` only (set `ZENTRA_AGENT_PORT` to change the port) and
runs only while the setting is on. Switching it off fails pending calls and closes the port.

## Connect

```sh
claude mcp add --transport http zentra http://127.0.0.1:18769/mcp --header "Authorization: Bearer <token>"
```

The chip shows this command with your token filled in. The token is 32 random bytes as hex in
`agent-token` in Zentra's data folder. **Reset token** replaces it and drops every agent that
holds the old one. A request with an `Origin` header, a `Host` other than `127.0.0.1` or
`localhost`, or a wrong token is refused.

## Limits

- `POST /mcp` only; the body is at most 4 MiB.
- A call times out after 30 s. `perf_sample` gets its `durationMs` on top, and `backtest` gets
  600 s. The cap is 10 min.
- Tools that change the app run one at a time, in call order.
- A script a user wrote is never overwritten or deleted: saving to it makes a copy named
  "<name> (agent)".

## Tools

`tab` and `cell` choose the chart; omit them for the tab in front and its active chart. Every
tool returns JSON text, except `screenshot`, which returns a PNG image. A failure comes back
as an error result with a message.

### `get_state`

List the tabs, their layouts and charts (symbol, timeframe, indicators, drawing count), the theme, the MT5 connection and the window state.

No parameters.

### `inspect_chart`

Describe what a chart currently draws: panes, series and overlays.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.

### `screenshot`

Capture a chart as a PNG, or with whole: true the visible layout of the tab.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `whole` (boolean): Capture the whole layout instead of one chart.

### `get_bars`

Read price bars from a data provider, for the chart's symbol and timeframe unless symbol or timeframe is given (the chart does not change). limit defaults to 500, at most 20000.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `symbol` (string): Symbol to read. Defaults to the chart's.
- `timeframe` (string): Timeframe to read, such as 15, 60 or 1D. Defaults to the chart's.
- `from` (number): Start time, as the provider takes it.
- `to` (number): End time, as the provider takes it.
- `limit` (integer): Bar count, default 500, max 20000.

### `get_logs`

Read the app's recent console errors and warnings.

- `since` (number): Only entries at or after this epoch ms.
- `level` (string): Only this level.

### `set_symbol`

Change a chart's symbol, as the symbol picker does (the layout saves it). Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `symbol` (string, required)

### `set_timeframe`

Change a chart's timeframe, as the timeframe menu does (for example "15", "60", "1D"). Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `timeframe` (string, required)

### `set_layout`

Set the tab's chart layout by id, such as "1", "2x1" or "2x2". Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `layout` (string, required)

### `set_active_cell`

Make a chart the tab's active one. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.

### `maximize_cell`

Maximize a chart within its tab. With restore: true, restore the layout instead. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `restore` (boolean)

### `set_active_tab`

Bring a tab to the front. Runs in call order.

- `id` (string, required): Tab id from get_state.

### `list_indicator_types`

List the built-in indicator types and the saved scripts that add_indicator takes.

No parameters.

### `add_indicator`

Add an indicator by type from list_indicator_types, with optional inputs. Goes through the app, so the user can undo it. Makes the target cell the active one first. Returns the new indicator's id and input schema. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `type` (string, required)
- `inputs` (object): Input values by key.

### `update_indicator`

Change an indicator's input values. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `id` (string, required)
- `inputs` (object, required): Input values by key.

### `remove_indicator`

Remove an indicator from a chart. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `id` (string, required)

### `add_drawing`

Add a drawing. points are {time (epoch ms), price} anchors; style is a partial drawing style (for example color, width). Returns the drawing id. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `type` (string, required): Drawing type, such as trendline, hline, vline, rect.
- `points` (array, required)
- `style` (object)

### `remove_drawing`

Remove a drawing by id. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `id` (string, required)

### `list_drawings`

List a chart's drawings (id, type, anchors, style).

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.

### `toggle_panel`

Open or close a side panel by id (get_state lists the open one). The Trade panel is refused. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `id` (string, required)
- `open` (boolean): Omit to flip it.

### `list_scripts`

List the saved scripts: id, name, kind (indicator or strategy), author (user or agent) and when each was last saved.

No parameters.

### `read_script`

Read a saved script's name, kind and source.

- `id` (string, required): Script id from list_scripts.

### `save_script`

Save a script. Without id, creates a new one. With the id of a script an agent wrote, updates it. With the id of a script the user wrote (or one the user has an unsaved draft of), saves a copy named "<name> (agent)" and returns its id: the original stays as it is. Returns the id, the kind and a syntax check. Runs in call order.

- `id` (string): Script id from list_scripts.
- `name` (string)
- `source` (string, required)

### `delete_script`

Delete a saved script. Only scripts an agent wrote can be deleted. Runs in call order.

- `id` (string, required): Script id from list_scripts.

### `run_script`

Add a saved script to a chart, or run its saved code where it already is. Makes the target cell the active one first. Returns the run's error (or null), the time it took in ms, and the script's indicator summary from the chart. Runs in call order.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `id` (string, required): Script id from list_scripts.

### `backtest`

Backtest a strategy over real bars. Give a saved script id, or source to run unsaved code. Uses the target chart's symbol and timeframe unless given, and its loaded span as the range unless from/to (epoch ms) are given. inputs override the script's inputs; properties override the strategy properties (initial_capital, order_size, order_size_type, pyramiding, leverage, spread_type, spread, commission, commission_type, slippage); both default to the values on the chart, else the script's defaults. Returns the statistics, drawdown and the assumptions used. trades: true adds the trade list, at most 1000. Runs headless and changes nothing on the chart.

- `tab` (string): Tab id from get_state. Defaults to the tab in front.
- `cell` (string): Chart id within the tab. Defaults to the tab's active chart.
- `id` (string): Saved script id from list_scripts.
- `source` (string): Unsaved strategy source. Give id or source, not both.
- `symbol` (string)
- `timeframe` (string)
- `from` (number): Range start, epoch ms.
- `to` (number): Range end, epoch ms.
- `inputs` (object): Script input values by key.
- `properties` (object): Strategy property values by key.
- `trades` (boolean): Include the trade list (at most 1000).

### `perf_sample`

Measure what the app does for durationMs (1000 to 60000): repaints per second (total and per tab), long animation frames by source, script runs, JS heap, running animations and CPU percent of the app process tree. Reads only. A hidden window throttles frames, and the report says so.

- `durationMs` (integer, required): Sample window in ms, 1000 to 60000.
