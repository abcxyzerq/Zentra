# Indicator scripts

You can write custom indicators in JavaScript directly inside Zentra. Open the **Script** tab in the right sidebar, write your code, and click **Add to chart** (or press `Ctrl+Enter`). Once the script is on the active chart, the button changes to **Update on chart** so you can apply edits right away.

Click **Save** (`Ctrl+S`) to store a script locally (**Add to chart** saves automatically too). A dot next to the script's name means you have unsaved edits; Zentra keeps your draft across restarts until you save. Click the script's name at the top of the editor to switch scripts, start a new indicator or strategy, or rename or delete the current one.

Saved scripts also appear under **My scripts** in the **Indicators** dialog, where you can add them to a chart, star favorites to pin them at the top, open them in the editor, or delete them. Script indicators save with your layout and show their inputs in the standard indicator settings dialog.

## How a script works

A script runs once across all loaded bars, not bar by bar. Price series are plain arrays ordered oldest-first, so `close[close.length - 1]` is the most recent close. Whenever new bars or ticks arrive, Zentra reruns the script.

Every indicator script does three things:

1. Declares its name with `indicator()`.
2. Defines settings with `input()`.
3. Draws series, boxes, or labels with `plot()`, `box()`, and `label()`.

```js
indicator('EMA', { overlay: true });

const length = input('length', 20, { title: 'Length', min: 1 });

plot(ta.ema(close, length), 'EMA', { color: '#f0b90b', width: 2 });
```

## Price series

| Name | Value per bar |
| --- | --- |
| `open`, `high`, `low`, `close` | Bar OHLC prices |
| `volume` | Bar volume (`0` if unavailable) |
| `time` | Bar open time in UTC milliseconds |
| `hl2`, `hlc3`, `ohlc4` | `(high + low) / 2`, `(high + low + close) / 3`, `(open + high + low + close) / 4` |

Custom series are arrays of numbers with one entry per bar. Use `null` or `NaN` to leave a gap on bars with no value.

## `symbolBars(symbol)`

Returns another symbol's prices, lined up with the chart's bars: `{ symbol, open, high, low, close }`, each an array with one entry per chart bar and `null` where that symbol has no bar at the bar's time. `symbol` is the resolved name, such as `'SP500'`.

Pass the value of a symbol input, so Zentra knows to load it:

```js
const other = symbolBars(input('cmp', '', { type: 'symbol', title: 'Comparison symbol' }));
const leads = close.map((c, i) => (other.close[i] == null ? null : c / other.close[i]));
```

An empty value reads the chart symbol's usual pair: NAS100 and SP500, US30 with SP500, XAUUSD and XAGUSD, EURUSD and GBPUSD, BTC and ETH. The other symbol loads over the same range and timeframe as the chart, on charts and in backtests. A strategy that calls `symbolBars()` does not run live yet: it stops with an error saying so.

## `indicator(title, options)`

| Option | Meaning | Default |
| --- | --- | --- |
| `overlay` | `true` draws on the price chart; `false` opens a separate pane | `true` |
| `precision` | Decimal places shown for values | Market precision |

## `input(key, default, options)`

Returns the user's chosen value from the indicator settings dialog, or `default`. Each `key` must be unique within the script. The type of `default` determines the input control:

| Default | Control |
| --- | --- |
| Integer (e.g. `14`) | Integer field |
| Decimal (e.g. `2.5`) | Decimal field |
| `true` or `false` | Checkbox |
| String (e.g. `'close'`) | Text field, or dropdown when `options` is provided |

| Option | Meaning |
| --- | --- |
| `title` | Label shown in settings (defaults to `key`) |
| `min`, `max`, `step` | Bounds and step size for numeric inputs |
| `options` | Array of strings for a dropdown |
| `type: 'color'` | Color picker (use a CSS color as the default, e.g. `'#2962ff'`) |
| `type: 'symbol'` | Symbol picker (use a string as the default; `''` means the chart symbol's usual pair). Pass its value to `symbolBars()` |
| `group` | Groups inputs under a section heading |
| `tooltip` | Help text shown next to the input |

## `plot(values, title, options)`

Draws a series on the chart. `values` can be an array (one value per bar) or a single number for a flat horizontal line. Boolean arrays plot as `1` and `0`.

| Option | Values | Default |
| --- | --- | --- |
| `color` | Any CSS color | Next color in the chart palette |
| `width` | Line width in pixels | `1` |
| `style` | `line`, `area`, `step`, `histogram`, `columns`, `circles`, `cross` | `line` |
| `lineStyle` | `solid`, `dashed`, `dotted` | `solid` |

## `box(left, right, top, bottom, options)`

Draws a filled rectangle from bar index `left` to `right` between prices `top` and `bottom`. Useful for gaps, ranges, and order blocks.

| Option | Values | Default |
| --- | --- | --- |
| `color` | Fill color (use transparency like `rgba(8, 153, 129, 0.2)`) | Light blue |
| `border` | Border color | None |
| `text` | Label at the right edge of the box | None |
| `textColor` | Label color | Matches fill |

## `label(bar, price, text, options)`

Places `text` at a bar index and price.

| Option | Values | Default |
| --- | --- | --- |
| `style` | `up`, `down`, `left`, `right`, `none` (text only) | `none` |
| `color` | Tag background color | None (text only) |
| `textColor` | Text color | Matches tag |
| `size` | `tiny`, `small`, `normal`, `large` | `small` |

Scripts can draw up to 500 boxes and 500 labels; anything beyond that is skipped.

## `ta` helpers

Each helper accepts a series (or a number) and returns an array matching the chart's length. Early bars without enough history are `null`.

| Helper | What it returns |
| --- | --- |
| `ta.sma(x, n)` | Simple moving average over `n` bars |
| `ta.ema(x, n)` | Exponential moving average |
| `ta.rma(x, n)` | Smoothed moving average (used by RSI and ATR) |
| `ta.wma(x, n)` | Weighted moving average |
| `ta.stdev(x, n)` | Standard deviation |
| `ta.highest(x, n)`, `ta.lowest(x, n)` | Rolling high or low over `n` bars |
| `ta.change(x, n = 1)` | Difference between `x` and its value `n` bars ago |
| `ta.rsi(x, n)` | Relative Strength Index (`0` to `100`) |
| `ta.tr()` | True range of each bar |
| `ta.atr(n)` | Average true range |
| `ta.crossover(a, b)` | `true` where `a` crosses above `b` |
| `ta.crossunder(a, b)` | `true` where `a` crosses below `b` |

For anything else, use standard JavaScript (`Math`, loops, helper functions). Note that JavaScript treats `null` as `0` in arithmetic, so check for `null` before combining series manually.

## Examples

### RSI in a separate pane

```js
indicator('RSI', { overlay: false, precision: 1 });

const length = input('length', 14, { min: 1 });

plot(ta.rsi(close, length), 'RSI', { color: '#7e57c2', width: 2 });
plot(70, 'Overbought', { color: '#787b86', lineStyle: 'dashed' });
plot(30, 'Oversold', { color: '#787b86', lineStyle: 'dashed' });
```

### Bollinger Bands

```js
indicator('Bands', { overlay: true });

const length = input('length', 20, { min: 1 });
const mult = input('mult', 2.0, { title: 'Width', step: 0.1 });

const basis = ta.sma(close, length);
const dev = ta.stdev(close, length);

plot(basis, 'Basis', { color: '#2962ff' });
// Keep warmup bars empty when basis is null.
plot(basis.map((b, i) => (b == null ? null : b + mult * dev[i])), 'Upper', { color: '#787b86' });
plot(basis.map((b, i) => (b == null ? null : b - mult * dev[i])), 'Lower', { color: '#787b86' });
```

### Custom loop: distance from EMA in ATRs

```js
indicator('EMA distance (ATR)', { overlay: false, precision: 2 });

const ema = ta.ema(close, input('length', 50));
const atr = ta.atr(14);

const out = [];
for (let i = 0; i < close.length; i++) {
    out.push(ema[i] == null || !atr[i] ? null : (close[i] - ema[i]) / atr[i]);
}

plot(out, 'Distance', { style: 'histogram', color: '#26a69a' });
```

## Strategies

To trade with a script, start with `strategy()` and call `target()`. See [Algo trading](algo-trading.md).

## Errors and limits

If a script throws an error, the **Script** tab shows the message and highlights the failing line in the editor. Scripts that take longer than 5 seconds are stopped automatically so they never freeze Zentra. Scripts run off the main chart thread and read the chart's own timeframe, its symbol and the symbols named by their symbol inputs.
