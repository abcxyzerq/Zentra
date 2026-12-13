# Algo trading

Zentra runs trading strategies written in JavaScript. A strategy is an
[indicator script](indicator-scripts.md) that also says which position it wants. Zentra
backtests it on the chart, and can run it live through **ZentraAlgo**, an Expert Advisor made
only for strategies. One ZentraAlgo runs every strategy: you do not need an Expert Advisor per
strategy.

```
MetaTrader 5 ── ZentraAlgo ──► Zentra: bars ─► your strategy ─► wanted position ─► ZentraAlgo trades it
```

## Install ZentraAlgo

1. Copy `ZentraAlgo.mq5` into MetaTrader 5's `MQL5/Experts` folder (**File > Open Data
   Folder**).
2. Compile it in MetaEditor.
3. Attach it to any one chart and allow **Algo Trading**.

ZentraAlgo connects to Zentra on its own channel, apart from ZentraBridge. Charts still read
their prices through ZentraBridge.

Its inputs limit what Zentra can do on the account:

| Input | Meaning | Default |
| --- | --- | --- |
| `InpMagicFrom`, `InpMagicTo` | The magic numbers strategies may use. Positions with any other magic, such as your manual trades, are never touched. | 770000 to 779999 |
| `InpMaxLots` | The largest position a strategy may ask for | 1.0 |
| `InpAllowTrading` | `false` stops all trading; prices still flow | `true` |
| `InpDeviation` | Allowed slippage, in points | 20 |

## Write a strategy

Start with `strategy()` instead of `indicator()`, and end with `target()`.

```js
strategy('MA cross', { overlay: true, volume: 0.1 });

const fast = ta.ema(close, input('fast', 9, { min: 1 }));
const slow = ta.ema(close, input('slow', 21, { min: 1 }));
const up = ta.crossover(fast, slow);
const down = ta.crossunder(fast, slow);
const atr = ta.atr(14);

// 1 = long, -1 = short, null = keep what you have.
const signal = close.map((_, i) => (up[i] ? 1 : down[i] ? -1 : null));
// A stop two ATRs away, set on the bar of the signal; null keeps the stop already set.
const sl = close.map((c, i) => (atr[i] == null ? null : up[i] ? c - 2 * atr[i] : down[i] ? c + 2 * atr[i] : null));

target(signal, { sl });

plot(fast, 'Fast', { color: '#f0b90b' });
plot(slow, 'Slow', { color: '#2962ff' });
```

A longer example, [`examples/sweep-ifvg-fvg.js`](examples/sweep-ifvg-fvg.js), waits for a
liquidity sweep, an inverted fair value gap and a fair value gap, enters on the gap's retest with
a 1:2 reward to risk, and draws every setup that opened a position with boxes and labels.

### `strategy(title, options)`

The same options as `indicator()`, plus `volume`: the lot size when `target()` gives none
(default 0.1). In a backtest, the strategy's **Order size** property takes its place; see
[Properties](#properties).

### `target(signal, options)`

`signal` holds one entry per bar:

| Value | Meaning |
| --- | --- |
| `1` | Be long |
| `-1` | Be short |
| `0` | Be flat: close the position |
| `null` | Keep the position you have |

| Option | Meaning |
| --- | --- |
| `volume` | Lots, a number or one per bar. A position keeps the size it opened with. |
| `sl`, `tp` | Stop loss and take profit **prices**, a number or one per bar. `null` keeps the level already set, so a trailing stop is a `sl` that moves each bar. A new position starts without one. |

Call `target()` once per script.

## When trades happen

A strategy decides on a **closed** bar, and the trade happens at the **next bar's open**.
The backtest and live trading follow the same rule, so a backtest never uses a price the
strategy could not have seen. Inside a bar, the stop loss and take profit fill at their
price; when one bar reaches both, the backtest takes the stop loss.

Each `1` or `-1` is a signal, and a signal opens at most one position. Once that position
closes by its stop loss, its take profit, or by hand in MetaTrader 5, the strategy stays flat
until its next signal, even though its last signal still says long or short. A script that
returns `1` on every bar it wants to be long gives a new signal each bar, so it opens again on
the next bar. ZentraAlgo remembers the last signal it traded for each magic number, also across
restarts of Zentra and MetaTrader 5.

## Backtest

Add the strategy to a chart from the **Script** tab, as you would an indicator. The chart
shows each entry and exit, and the Script tab shows the result: net profit, trades, win rate,
profit factor and maximum drawdown.

To try other settings, open the strategy's settings from its legend and change its inputs;
the backtest runs again at once. The backtest uses the symbol's tick value, lot limits and
current spread from MetaTrader 5, and has no swap.

### Properties

The **Properties** tab of a strategy's settings sets the account and the costs its backtest
assumes. They are saved with the strategy on the chart.

| Property | Meaning |
| --- | --- |
| Initial capital | The starting balance (default 10 000). |
| Order size | The size of each position when the script gives `target()` no `volume`: **Lots**; **% of equity**, the position's worth as a share of the equity; or **% risk**, sized so its stop loss costs that share of the equity, which needs an `sl`. It starts at the `volume` of `strategy()`. |
| Pyramiding | How many positions the strategy may hold in one direction (default 1). A new signal on the side already held adds a position while fewer are open; a reverse or a flat signal closes them all. |
| Leverage | The account leverage, for the margin check (default 1:100). |
| Spread | The symbol's own spread, or a fixed number of points. |
| Commission | Paid on the entry and again on the exit: per lot, a percent of the trade's worth, or per order. |
| Slippage | Points a market entry, a market exit or a stop loss fills worse than its price. Take profits fill at their price. |

Properties apply to the backtest only. Live trading sizes each position from the script and
pays the account's real costs, one position per signal.

### Backtest over a range

The **Backtest** tab in the right sidebar tests a strategy over a range you pick. Click
**Backtest** at the foot of the Script tab to open it on the strategy you are writing, or pick a
strategy from the list at its top. The range list beside it holds the last month, 3 months,
6 months or year, and **Custom** for two dates.

The test runs by itself, and again whenever you change the range, the strategy, its code, or
its inputs and properties. Changes in the settings dialog run it once, when you click **OK**;
**Cancel** leaves the result as it was. It uses the chart's symbol and timeframe, and the inputs and
properties of the strategy on the chart, or the script's defaults when it is not on it. The
button beside the strategy opens its settings, adding it to the chart first when needed. The
test loads the range's bars from MetaTrader 5, so it can reach further back than the chart
shows, plus a few hundred bars before the start so the strategy's averages are ready; no trade
opens before the start. It follows the same rules as the backtest on the chart.

The result has three tabs:

- **Overview**: the net P&L with its curve, or the drawdown, and the win rate, profit factor,
  maximum drawdown and commission paid.
- **Trades**: every trade. Click one to show it on the chart.
- **Report**: the gross profit and loss, average win and loss, longest streaks, average holding
  time, long and short trades, how the trades' returns are spread, and the account and costs
  the test assumed.

### Test several inputs

Turn on **Test several inputs** to run the strategy over many input values at once. Each number
input gets a **From**, a **To** and a **Step**; the test runs every combination of their values,
and inputs left empty keep their value. A test runs at most 200 combinations.

The tabs then show the best run, and the list above them names its inputs. Pick what "best"
means from that list: the net P&L, the profit factor, the win rate or the smallest maximum
drawdown. **Show more runs** lists every run with its net P&L, profit factor, win rate, maximum
drawdown and number of trades, best first; click one to show it in the tabs. The ranges do not
change the strategy's inputs on the chart.

## Run live

Live trading places real orders. Try a strategy on a demo account first.

1. Select the strategy in the **Script** tab, with its chart in front.
2. Click **Start live**, then **Confirm start**. The strategy trades the chart's symbol and
   timeframe, with the inputs the strategy has on that chart, under its own magic number.
3. **Stop live** stops it. Its open position stays open with its stop loss and take profit:
   close it in MetaTrader 5 if you want.

Each time a bar closes, Zentra reruns the strategy and sends ZentraAlgo the position it wants;
ZentraAlgo opens, closes, reverses or moves stops to match. Edits to the script apply after you
stop and start the strategy again. Live strategies start again when Zentra starts.

If Zentra closes or loses the connection, positions stay open, protected by their stop loss
and take profit on the trade server. When Zentra connects again, it sends every strategy's
wanted position again; ZentraAlgo does nothing where the account already matches, so a
restart never opens a position twice.
