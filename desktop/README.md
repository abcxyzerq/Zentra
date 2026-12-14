# Zentra Desktop Guide

Zentra uses your system webview to chart market data from MetaTrader 5. Drawings, scripts, journal entries, and workspace settings are all saved locally on your computer. Zentra uses built-in indicators and JavaScript scripts; it does not run Pine scripts.

## Install and build

Install Node.js 22 or later and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), including Rust and your system's native build tools. Then run:

```sh
npm ci
npm run desktop
```

To build an installer for your OS, run `npm run desktop:package`. Installers are saved under `src-tauri/target/release/bundle/`. Windows requires Microsoft C++ Build Tools and WebView2; Linux requires WebKitGTK and the standard Tauri system packages. The repository LICENSE and NOTICE apply.

## Connect MetaTrader 5

The `ZentraBridge` Expert Advisor in [`mt5/ZentraBridge.mq5`](mt5/ZentraBridge.mq5) streams your terminal's symbols, price history, and live ticks to Zentra. It also executes the orders you confirm in Zentra's **Trade** panel, and never trades on its own.

Local apps on your computer can read data from the bridge, but only Zentra's own windows can place or modify trades: Zentra generates a secret in memory at startup, and the bridge rejects orders from any connection without it.

1. In MetaTrader 5, open **File > Open Data Folder** and copy both `ZentraBridge.mq5` and `ZentraTickSync.mq5` into `MQL5/Experts/`. Open `ZentraBridge.mq5` in MetaEditor and compile it (this compiles `ZentraTickSync` too). `ZentraTickSync` downloads ticks in the background for 15- and 30-second charts so the main bridge stays responsive.
2. Open **Tools > Options > Expert Advisors**, check **Allow WebRequest for listed URL**, and add `127.0.0.1`. Without this, MetaTrader 5 blocks the connection (error 4014 in the **Experts** log).
3. Drag **ZentraBridge** from the Navigator onto any chart and click **OK**. If you want to place trades from Zentra, also check **Allow Algo Trading** on the Expert Advisor's **Common** tab and turn on **Algo Trading** in the terminal's toolbar.
4. Start Zentra. The chart's top-left corner will show `Zentra Bridge … connected`, and Zentra will show **Connected to MetaTrader 5**.

It doesn't matter which symbol or timeframe you attach the Expert Advisor to; one instance serves every symbol your broker offers. Leave it attached and it will reconnect automatically whenever Zentra starts.

### Bridge options

| Input | Default | What it does |
| --- | --- | --- |
| Zentra port | `18765` | Change this together with `ZENTRA_MT5_TERMINAL_PORT` if port 18765 is already in use. |
| Server time conversion | Auto | Detects your broker's UTC offset, including US daylight saving. Switch to **Fixed** if detection is off for your broker. |
| Max bars per history request | `50000` | Caps how many bars are sent per request. Your terminal's **Max bars in chart** setting also applies. |
| Magic number of Zentra orders | `7701` | Tags orders placed by Zentra so other Expert Advisors can tell them apart. |
| Max slippage for market orders | `20` | Maximum allowed slippage in points when filling a market order. |

Charts connect to the bridge at `ws://127.0.0.1:18766`. Set `ZENTRA_MT5_CHART_PORT` to move it, and pass the same URL to `new Mt5Provider({ url })`. Both ports accept local connections only.

### How bar times work

Intraday bars are converted from your broker's server time to UTC. Daily, weekly, and monthly bars keep your broker's calendar date so sessions that open the evening before in UTC still show under the right day.

## Trade

Click **Trade** at the top right to open the Trade panel. It targets the active chart's symbol, and the header shows your current equity and whether the account is demo or real.

- **Order types.** Click **Sell** or **Buy** on the price tiles, then choose **Market** or **Pending**. For pending orders, drag or type your entry price; Zentra automatically sends a Limit or Stop based on where the price sits relative to the market.
- **Stop loss and take profit.** Toggle either switch to enter a price. The field shows the distance from your entry, while **Est. loss**, **Est. profit**, and **R:R** update live.
- **Position sizing.** Size by **Risk % of balance**, **Risk amount**, or fixed **Lots**. Risk-based sizing calculates volume from the terminal's tick value in your account currency and requires a stop loss. Sizes round down to the symbol's volume step. Use the chips below the input for quick presets.
- **From a drawing.** Select a **Long Position** or **Short Position** drawing on the chart to copy its entry, stop loss, and take profit straight into the Trade panel.
- **Two-click confirmation.** Placing an order, closing a position, or cancelling an order requires a second click on the same button within five seconds. A progress bar on the button shows how much time is left.
- **Account guards.** At the bottom of the Trade panel, you can turn on prop-firm guards per account: block orders around high-impact news, past a daily loss limit (including floating P&L and orders whose stop loss would breach the limit), without a stop loss, over a risk cap, against an existing trade on the same symbol, or past a max number of open trades or orders per minute. Guards never block closing a position, cancelling an order, or moving a stop. The trading day resets at 00:00 server time (17:00 New York). When the news guard is on, Zentra fetches a public weekly economic calendar once an hour using `curl`.

### Managing trades on the chart

Open positions and pending orders appear as horizontal price lines: solid for open positions, dashed for pending orders, and dotted for stop losses (orange) and take profits (green).

- Drag a pending order's tag to move its entry price; its stop loss and take profit move with it.
- Drag a stop loss or take profit tag to adjust it, or drag the dashed **SL** / **TP** chip beside an entry line to add one. Press `Esc` while dragging to cancel.
- Click **×** twice within five seconds to close a position, cancel an order, or remove an SL/TP.
- Click **BE** twice on an open position to move its stop loss to breakeven (or a small buffer in profit, configurable under **Trading** in chart settings).
- Right-click the chart and choose **Add alert at this price** to set a price alert. Click **×** on the alert tag to remove it.

Recent closed trades appear on the chart as entry/exit arrows joined by a dashed line (green for wins, red for losses). Zentra also sends system notifications when orders fill or alerts trigger. You can turn either off under **Trading** in chart settings.

An open position's entry price cannot be moved. If your broker rejects a modification, the line snaps back and shows the broker's message.

## Journal

Click **Journal** in the right sidebar to open Zentra Journal over your charts, or click the restore button in the header to dock it as a column. The journal ([`journal/`](journal/)) reads closed deals from your MetaTrader 5 account whenever it opens and whenever a position opens or closes.

Everything is stored locally in Zentra's data folder under `journal/` (`journal.json` and `shots/` for screenshots). If you have an older `journal/journal.db` file from an earlier build, Zentra imports it the first time you open the new journal and leaves the original file untouched. In browser preview mode (`npm run desktop:web:dev`), journal data is saved in browser storage.

## Indicator scripts and strategies

Click **Script** in the right sidebar to open the JavaScript editor, then click **Add to chart** to run your script on the active chart. See [`docs/indicator-scripts.md`](docs/indicator-scripts.md) for the script API and examples.

If a script starts with `strategy()`, it acts as a trading strategy: on a chart it shows its backtest, and in the main window it can trade live (after confirmation) through the `ZentraAlgo` Expert Advisor (`mt5/ZentraAlgo.mq5`) on its own relay channel (TCP 18767 for MetaTrader 5, WebSocket 18768 for Zentra). See [`docs/algo-trading.md`](docs/algo-trading.md) for details.

## Agents

Zentra includes an optional local MCP server so coding agents can write and test scripts, run backtests, profile performance, and control charts. It is off by default.

1. Open a chart's settings, go to **Advanced > Agents**, and turn on **Allow agents**. An **Agent** chip appears in the title bar.
2. Click the chip and copy the connect command, which includes the port and your local token.
3. Run that command in your agent's terminal. The server binds to `127.0.0.1` only.

Agents can read bars, switch symbols, timeframes, and layouts, manage indicators and drawings, save and run scripts, run backtests, and sample performance. They cannot place, modify, or close orders, start a live strategy, or open the Trade panel. Click **Reset token** in the chip or turn the setting off at any time to disconnect all agents. See [`docs/agent-bridge.md`](docs/agent-bridge.md) for the full tool list.

## Troubleshooting

- **Order button is disabled with "Algo Trading is off".** Turn on **Algo Trading** in MetaTrader 5's toolbar, and check **Allow Algo Trading** in the ZentraBridge properties (`F7` on its chart).
- **An order is rejected.** The message shown is your broker's own reason (such as an invalid stop distance or a closed market).
- **The chart keeps loading.** Check the **Experts** tab in MetaTrader 5's Toolbox. Error `4014` means `127.0.0.1` is missing from **Tools > Options > Expert Advisors > Allow WebRequest for listed URL**.
- **First load of a weekly or monthly chart is slow.** MetaTrader 5 builds those bars from minute data the first time they are requested; subsequent loads are fast.
- **Missing bars after a disconnect.** Live updates resume once the terminal reconnects. Switch timeframes or reload the chart to fill any gap that formed while disconnected.

## Code layout

`app.ts` builds the main window and `popout-window.ts` builds popped-out chart windows. Both wire the modules below together and create charts through `shell/workspace.ts`, so pop-out windows have the same tools and trading controls as tabs:

- `trading/` — account feed, Trade panel, order ticket, on-chart position/order lines, one-click Buy/Sell, fill sounds, notifications, alerts, closed trades, and account guards.
- `replay/` — bar replay bar, demo replay account, and session timing.
- `shell/` — tabs, themes, presets, layouts, shortcuts, quick wheel (hold `Alt` over a chart), pop-out windows, Journal panel, Script panel, and Backtest panel.
- `algo/` — strategy execution, backtest runner, sweeps, Monte Carlo simulation, and export.
- `journal/` — trade journal model, overview, activity heatmap, calendar, and reports.
- `agent/` — local MCP bridge and tools.
- `lib/` — shared DOM helpers, listeners, storage, formatting, and shell bridge.
- `indicators/` — built-in Killzones, HTF Candles, Macros, SMT, Session Volume Profile, Session Levels, CISD, and Opening Gaps, plus `indicators/script/` for custom JS scripts.
- `mt5/` — `ZentraBridge.mq5`, `ZentraTickSync.mq5`, and `ZentraAlgo.mq5`.

## Side panels

Every right-sidebar panel (Trade, Backtest, Script, Journal, and any new panel) follows the same layout and styling rules. `test/desktop-panel-rules.test.ts` checks the first two rules automatically on every file that calls `registerSidePanel`:

- **Beside the charts, under the top bar.** Keep the default placement; never use `placement: 'column'`, which pushes the panel up beside the top bar where the shell does not round its corners. Panels that act as a full work surface should set `maximizable: true`.
- **Use the app font and theme tokens.** Set `font:13px/1.4 var(--vela-font, sans-serif)` and `color:var(--vela-fg)` on the panel root, and pull all colors from `--vela-*` variables. Do not hardcode a font family (Zentra Journal is the only exception, using the system font for large numbers).
- **Panel surface.** Leave the root background unset so the shell draws the rounded card. Tool panels (Trade, Account, Backtest) use a white column with gray blocks: add the root class to the list in `shell/theme.ts` and style blocks with `var(--vela-surface-sunken)`, no border, and `10px` radius. Other panels (Script, Journal) stay sunken cards with raised blocks using `var(--vela-surface)`.
- **Shell header.** Keep the default header (title, maximize, close). If a panel draws its own (`header: 'none'`), wire its close button to `header.close()`.
- **Spacing.** Inner toolbars or header rows use `padding:8px 10px` with a `var(--vela-border)` bottom border.
- **`hidden` must hide.** Put any authored `display` on a toggleable element under `:where(:not([hidden]))` so the `hidden` attribute still works.
- **Floating menus and popovers.** Pass `host: ctx.host` to menus and popovers, and give `Popover` a `className` that sets its background, border radius, and shadow.
