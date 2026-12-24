# Algo trading

Zentra lets you write trading strategies in JavaScript. A strategy works like an [indicator script](indicator-scripts.md), except it also tells Zentra what position it wants on each bar. Zentra backtests it in the Backtest panel and trades it live from the **Strategies** canvas through **ZentraAlgo**, a dedicated MetaTrader 5 Expert Advisor. One `ZentraAlgo` instance handles all your strategies.

```
MetaTrader 5 ── ZentraAlgo ──► Zentra: bars ─► your strategy ─► wanted position ─► ZentraAlgo trades it
```

## Install ZentraAlgo

1. Copy `desktop/mt5/ZentraAlgo.mq5` into MetaTrader 5's `MQL5/Experts` folder (**File > Open Data Folder**).
2. Compile it in MetaEditor.
3. Attach it to any chart and enable **Algo Trading**.

`ZentraAlgo` uses its own channel separate from `ZentraBridge`, so keep `ZentraBridge` attached for chart prices and manual trading.

Use these inputs on `ZentraAlgo` to limit what strategies can do on your account:

| Input | What it controls | Default |
| --- | --- | --- |
| `InpMagicFrom`, `InpMagicTo` | Range of magic numbers reserved for strategies. Manual trades and other EAs are never touched. | `770000` to `779999` |
| `InpMaxLots` | Maximum position size a strategy can request. | `1.0` |
| `InpAllowTrading` | Set to `false` to pause all strategy orders while keeping prices flowing. | `true` |
| `InpDeviation` | Maximum allowed slippage in points. | `20` |

## Write a strategy

Start with `strategy()` instead of `indicator()`, and end with `target()`:

```js
strategy('MA cross', { overlay: true, volume: 0.1 });

const fast = ta.ema(close, input('fast', 9, { min: 1 }));
const slow = ta.ema(close, input('slow', 21, { min: 1 }));
const up = ta.crossover(fast, slow);
const down = ta.crossunder(fast, slow);
const atr = ta.atr(14);

// 1 = long, -1 = short, null = keep current position.
const signal = close.map((_, i) => (up[i] ? 1 : down[i] ? -1 : null));
// Set a 2-ATR stop on the signal bar; null keeps the existing stop.
const sl = close.map((c, i) => (atr[i] == null ? null : up[i] ? c - 2 * atr[i] : down[i] ? c + 2 * atr[i] : null));

target(signal, { sl });

plot(fast, 'Fast', { color: '#f0b90b' });
plot(slow, 'Slow', { color: '#2962ff' });
```

For a complete example, see [`examples/sweep-ifvg-fvg.js`](examples/sweep-ifvg-fvg.js). It looks for a liquidity sweep, an inverted fair value gap, and a fair value gap, enters on the retest with a 1:2 risk-to-reward ratio, and draws each setup on the chart. [`examples/hvn-absorption.js`](examples/hvn-absorption.js) builds a volume profile (rolling, the previous day or the previous week), waits for price to touch a high volume node and show absorption, and targets the next node on the other side. [`examples/ny-open-breakout.js`](examples/ny-open-breakout.js) trades the break of the first 30 minutes of the New York session in the direction of the daily trend, once a day, and is flat by 16:00.

### `strategy(title, options)`

Takes the same options as `indicator()`, plus `volume` for the default lot size when `target()` omits it (default `0.1`). In a backtest, the **Order size** setting in **Properties** overrides this; see [Properties](#properties).

### `target(signal, options)`

`signal` is an array with one entry per bar:

| Value | Meaning |
| --- | --- |
| `1` | Long |
| `-1` | Short |
| `0` | Flat (close any open position) |
| `null` | Hold whatever position is currently open |

| Option | Meaning |
| --- | --- |
| `volume` | Lot size as a number or per-bar array. An open position keeps its entry size. |
| `sl`, `tp` | Stop loss and take profit **prices** as a number or per-bar array. `null` leaves an existing level unchanged, so you can trail a stop by updating `sl` bar by bar. |

Call `target()` once per script.

## When trades happen

Strategies evaluate on **closed** bars and execute at the **next bar's open**. Both backtests and live runs follow this rule so a backtest never peeks at future prices. Inside a bar, stop losses and take profits fill at their exact prices; if one bar touches both, the backtest assumes the stop loss filled first.

Each `1` or `-1` is a signal that opens at most one position. If that position closes by SL, TP, or manually in MetaTrader 5, the strategy waits for the next signal before entering again. Returning `1` on every bar while in a trade counts as a new signal each bar and will re-enter on the next bar. `ZentraAlgo` remembers the last traded signal per magic number across restarts of both Zentra and MetaTrader 5.

## Backtest

When you add a strategy to a chart, it marks entries and exits on the chart and shows summary stats (net profit, trades, win rate, profit factor, max drawdown) in the **Script** tab. In the main window, adding a strategy to a chart also offers to trade it live (see [Run live](#run-live)). To test a strategy without live trading, use the **Backtest** panel.

Changing a strategy's inputs on a chart reruns its chart backtest immediately, using your broker's tick value, lot limits, and current spread (without swap).

### Properties

Open a strategy's settings and switch to **Properties** to configure the simulated account and trading costs. Chart strategies store their own properties. The **Backtest** panel keeps one set under **Setup** > **Properties**, which every strategy in a run uses, so a comparison tests them all on the same account and costs.

| Property | What it sets |
| --- | --- |
| Initial capital | Starting balance (default `10000`). |
| Order size | Used when `target()` gives no `volume`: fixed **Lots**, **% of equity** (position value as a share of equity), or **% risk** (sized so the stop loss loses that share of equity; requires `sl`). |
| Pyramiding | Max open positions allowed in the same direction (default `1`). |
| Leverage | Account leverage for margin checks (default `1:100`). |
| Spread | Use the symbol's live spread or a fixed number of points. |
| Commission | Charged on both entry and exit: per lot, percent of trade value, or per order. |
| Slippage | Points worse than the target price for market entries, market exits, and stop losses. Take profits fill without slippage. |

Properties affect backtests only. Live trading uses your script's sizing and your broker's actual spreads, commissions, and fills.

### Backtest panel

Open the **Backtest** tab in the right sidebar (or click **Backtest** at the bottom of the Script tab) to test a strategy over a chosen date range and market set without adding it to a chart.

1. The buttons at the top of the panel name the strategy, symbols, timeframes, dates and properties of the test. Click one to open that part of **Setup**. Its sections are:
   - **Strategies & inputs**: pick up to six strategies. Each keeps its color in the order you picked it. **Inputs** on a strategy's row shows its inputs, with links to save them as a preset or reset them to the script's defaults; the menu beside it applies a preset. Any input you leave untouched uses the script's default.
   - **Markets & dates**: one or more symbols and timeframes, and the date range (1M, 3M, 6M, 1Y, YTD or **Custom** dates).
   - **Properties**: the account and costs every strategy in the run uses. With **Order size from each script** on, each strategy trades the size its `strategy()` call gives.
   - **Optimize**: the inputs to sweep for each strategy (see [Test several inputs](#test-several-inputs)).
   - **Out-of-sample**: see [Out-of-sample check](#out-of-sample-check).

   The foot of the dialog counts the runs. **Save** keeps your changes, **Save & run** keeps them and starts the test, and **Cancel** or Escape discards them.
2. Click **Run** to start, or **Stop** to cancel a running test. The strategies run one after another. Beside the buttons, a progress bar shows the runs done of the total, the strategy and market in progress, and the time left. Changing settings or code leaves your current results visible until you click **Run** again.

The panel fetches historical bars from MetaTrader 5 for your full range plus a warmup window before the start date so moving averages and indicators are ready on bar one. The warmup is one year, or 30,000 bars on short timeframes: about 20 days on `1` and 100 days on `5`. No trades open during warmup.

Results are organized into these tabs:

- **Compare** — Shown when two or more strategies ran. One tile per strategy with its net result, profit factor, drawdown, trades and in-sample against out-of-sample result, then their equity curves on one chart, the result by market, in sample against out of sample, how trades ended, and a market-by-strategy table. Click a strategy to open it in the other tabs.
- **Performance** — The key figures, the equity curve over its drawdown, and average, best and worst trades. Below them: long against short, the result by day and weekday, an activity calendar, and the account and costs assumed, with the commission paid.
- **Trades** — Every simulated trade; click one to jump to it on the chart. Below the list: the P&L distribution, win rate, average and largest wins and losses, and holding times, each for all, long and short trades.
- **Simulation** — Monte Carlo resampling or shuffling of your trades (probability of profit, median outcome, P95/P99 drawdown, risk of ruin, and streak odds) or live curves streamed during a parameter sweep.
- **Sweep** — Ranked table of runs from a sweep or multi-market test, with **All Runs**, **Best per Symbol**, a **Matrix** of symbols by timeframes that shades better results more strongly and rings the run on view, and filters for symbol, timeframe, trade count, profit factor, win rate, and drawdown. Its header stays in view while you scroll.

After a run of several strategies, markets or inputs, a line above the results names the strategy, market and inputs on view; with several strategies, click it to pick another.

### Out-of-sample check

Turn on **Out-of-sample check** under **Setup** > **Out-of-sample** to hold back the last part of the range (10–50%, a third by default). A sweep then ranks runs on the in-sample part only, and the held-back part scores them: the **Sweep** tab shows each run's in-sample and out-of-sample result, its profit factor in each, how much of its in-sample pace it kept, and a check. A run fails the check when it has too few in-sample trades, loses in sample, has an out-of-sample profit factor under the limit, or keeps less of its pace than the limit. You can change each limit over the table.

A run whose neighbors (one input one step away) did far worse in sample is marked **Lone peak**: a result that sharp may be luck. It is a warning only, unless you turn on **Also cut lone peaks**. Over the table, a summary counts every combination tested, not only the top runs: how many hold up, how many are profitable out of sample, why the rest were cut, and a chart of each combination's in-sample against out-of-sample result. **Hide overfit** leaves only the runs that hold up.

### Presets

The star at the end of a **Sweep** row saves that run's inputs as a preset of its strategy, with its result. Under **Setup** > **Strategies & inputs**, the menu beside each strategy applies one of its presets, and its **Inputs** show **Save as preset…** for the inputs set now and **Presets…**, which lists the strategy's presets newest first with the result each was saved with, to apply or delete one.

### Export

**Export** in the panel header saves the report as an Excel workbook, an HTML file or a SpreadsheetML file. After a run of two or more strategies it offers the comparison too: a sheet with each strategy's best run on every market, then the full report of each strategy's best run. The other choice saves the strategy on view, with its sweep runs.

### Test several inputs

Under **Setup** > **Optimize**, pick a strategy and turn on its sweep to test multiple parameter values in parallel across background workers:

- Numeric inputs take **From**, **To**, and **Step**.
- Option and boolean inputs let you select which values to include.
- Left-blank inputs stay at their single value.

Zentra ranks runs by your chosen metric (net P&L, profit factor, win rate, or smallest max drawdown) and keeps the top 100 runs per metric. Click any run in **Sweep** to load its curves, analysis, and trades into the other tabs. Sweeps never alter the inputs of a strategy on your chart.

## Run live

Live trading sends real orders to MetaTrader 5. Test new strategies on a demo account first.

Strategies never run on the workspace's charts. They trade from the **Strategies** button in the right sidebar of the main window: an endless canvas of small line charts and strategy cards. A line from a strategy to a chart is one live run of that strategy on the chart's symbol and timeframe, with its own inputs and its own magic number.

1. Click **+ Symbol** to put a chart on the canvas, and pick its timeframe. **Preset** on the chart applies one of your saved layout presets, for its indicators. Drag a chart's or a card's bottom-right corner to resize it. Scroll and zoom a chart as on a tab; right-click it to reset its view or open its settings, which the chart keeps.
2. Click **+ Strategy**, or **Add to Strategies** in the **Script** tab, to put a strategy's card on the canvas.
3. Drag from the dot on the strategy's card to the dot on the chart, or the other way. Zentra asks for the link's inputs, starting from the script's defaults, a saved preset or another chart's link, and for its order size and pyramiding.
4. Pick **Paused** to see the strategy's signals on the chart without trading, or **Live** to send real orders from the next bar close.

A chart can run several strategies, and a strategy can run on many charts. The line says whether the run is live, paused or stopped: solid in the accent color while it trades, dashed otherwise. A linked chart shows, for each strategy on it, when it started, its magic number, its position and its open P&L; strategies that share a chart get a colored dot each. The gear on a strategy's card changes the inputs and size of its link, or asks which chart's when it runs on several, and the label on the line pauses or starts it, opens it in the Backtest panel, or unlinks it. Pausing or unlinking a live run leaves its position open with its SL and TP; close it in MetaTrader 5 if needed. When a strategy's code changes, its card offers to update its live runs. **Orders** in the toolbar shows or hides a side panel that lists each link's open positions and pending orders, with their entry, stops and P&L.

**Shared settings** set the order size and pyramiding that every link uses unless it has its own: the script's own size, a number of lots, a share of the equity at the account's leverage, or the share of the equity the stop loss risks. A size is worked out once for each signal, so a restart or a resent signal never resizes an open position. Pyramiding above 1 adds a position at each new signal in the same direction, up to that number, and needs ZentraAlgo 1.1.

Strategies that ran on charts in earlier versions move onto the canvas the first time Zentra starts: a live run keeps trading under its magic number, and a strategy saved in a layout comes back as a paused link. Popped-out windows do not trade live.

On every bar close, Zentra reruns the strategy and sends the target position to `ZentraAlgo`, which opens, closes, reverses, or updates stops to match. Live strategies resume automatically when Zentra restarts. If Zentra closes or disconnects, open positions remain protected by their stop loss and take profit on the broker's server, and reconnecting never opens duplicate trades.
