# Algo trading

Zentra lets you write trading strategies in JavaScript. A strategy works like an [indicator script](indicator-scripts.md), except it also tells Zentra what position it wants on each bar. Zentra backtests it on the chart or in the Backtest panel, and can trade it live through **ZentraAlgo**, a dedicated MetaTrader 5 Expert Advisor. One `ZentraAlgo` instance handles all your strategies.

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

For a complete example, see [`examples/sweep-ifvg-fvg.js`](examples/sweep-ifvg-fvg.js). It looks for a liquidity sweep, an inverted fair value gap, and a fair value gap, enters on the retest with a 1:2 risk-to-reward ratio, and draws each setup on the chart.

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

Open a strategy's settings and switch to **Properties** to configure the simulated account and trading costs. Chart strategies store their own properties; the **Backtest** panel keeps separate settings per strategy under **Inputs & Properties…**.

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

1. Pick up to six strategies with **+ Strategy** or the checkboxes under **Setup**, then a date range (1M, 3M, 6M, 1Y, or **Custom** dates) and one or more symbols and timeframes. Each strategy keeps its color in the order you picked it.
2. Adjust **Inputs & Properties…** if needed. Any input you leave untouched uses the script's default.
3. Click **Run** to start, or **Stop** to cancel a running test. The strategies run one after another. Changing settings or code leaves your current results visible until you click **Run** again.

The panel fetches historical bars from MetaTrader 5 for your full range plus a warmup window before the start date so moving averages and indicators are ready on bar one. No trades open during warmup.

Results are organized into these tabs:

- **Compare** — Shown when two or more strategies ran. One tile per strategy with its net result, profit factor, drawdown, trades and in-sample against out-of-sample result, then their equity curves on one chart, the result by market, in sample against out of sample, how trades ended, and a market-by-strategy table. Click a strategy to open it in the other tabs.
- **Performance** — Net P&L, equity and drawdown curves, win rate, profit factor, max drawdown, and commission paid.
- **Trades** — Breakdown of gross profit/loss, average win/loss, streaks, holding times, long vs. short performance, return distribution and activity calendar, followed by every simulated trade. Click a trade to jump to it on the chart.
- **Simulation** — Monte Carlo resampling or shuffling of your trades (probability of profit, median outcome, P95/P99 drawdown, risk of ruin, and streak odds) or live curves streamed during a parameter sweep.
- **Sweep** — Ranked table of runs from a sweep or multi-market test, with **All Runs**, **Best per Symbol**, a **Symbol × Timeframe** matrix, and filters for symbol, timeframe, trade count, profit factor, win rate, and drawdown. Its header stays in view while you scroll.

With several strategies, the chips over **Performance**, **Trades**, **Simulation** and **Sweep** pick which strategy those tabs show.

### Out-of-sample check

Turn on **Out-of-sample check** under **Setup** to hold back the last part of the range (10–50%, a third by default). A sweep then ranks runs on the in-sample part only, and the held-back part scores them: the **Sweep** tab shows each run's in-sample and out-of-sample result, its profit factor in each, how much of its in-sample pace it kept, and a check. A run fails the check when it has too few in-sample trades, loses in sample, has an out-of-sample profit factor under the limit, or keeps less of its pace than the limit. You can change each limit over the table.

A run whose neighbors (one input one step away) did far worse in sample is marked **Lone peak**: a result that sharp may be luck. It is a warning only, unless you turn on **Also cut lone peaks**. Over the table, a summary counts every combination tested, not only the top runs: how many hold up, how many are profitable out of sample, why the rest were cut, and a chart of each combination's in-sample against out-of-sample result. **Hide overfit** leaves only the runs that hold up.

### Presets

The star at the end of a **Sweep** row saves that run's inputs as a preset of its strategy, with its result, and optionally its properties. **Presets** in the panel header lists the presets of the strategy in front, newest first, with the result each was saved with: **Apply** loads one into **Inputs & Properties…**, and **Save current inputs…** saves what is set now. The menu beside each strategy under **Setup** picks one of its presets too.

Use **Export** in the panel header to save the report as an HTML file or an Excel workbook.

### Test several inputs

Turn on **Test several inputs** to sweep multiple parameter values in parallel across background workers:

- Numeric inputs take **From**, **To**, and **Step**.
- Option and boolean inputs let you select which values to include.
- Left-blank inputs stay at their single value.

Zentra ranks runs by your chosen metric (net P&L, profit factor, win rate, or smallest max drawdown) and keeps the top 100 runs per metric. Click any run in **Sweep** to load its curves, analysis, and trades into the other tabs. Sweeps never alter the inputs of a strategy on your chart.

## Run live

Live trading sends real orders to MetaTrader 5. Test new strategies on a demo account first.

1. Add the strategy to a chart in the main window using **Add to chart** in the **Script** tab or **My scripts** in the **Indicators** dialog.
2. Zentra prompts you to confirm. Click **Start live** to run it on that chart's symbol and timeframe under its own magic number, or **Cancel** to leave the chart unchanged.
3. To adjust a live strategy, change its inputs in settings or edit its code and click **Update on chart**. The live run updates immediately on closed bars.
4. Remove the strategy from the chart to stop it. Any open position stays open with its SL and TP; close it manually in MetaTrader 5 if needed.

A strategy runs live on one chart at a time—adding it to another chart moves the live run there. Popped-out windows show backtests only and do not trade live.

On every bar close, Zentra reruns the strategy and sends the target position to `ZentraAlgo`, which opens, closes, reverses, or updates stops to match. Live strategies resume automatically when Zentra restarts. If Zentra closes or disconnects, open positions remain protected by their stop loss and take profit on the broker's server, and reconnecting never opens duplicate trades.
