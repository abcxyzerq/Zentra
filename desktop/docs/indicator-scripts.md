# Indicator scripts

Zentra runs indicators you write yourself in JavaScript. Open the **Script** tab in the right
sidebar, write a script, and click **Add to chart** (or press Ctrl+Enter). Once the script is on
the chart in front, the button reads **Update on chart** and applies your edits to it.

Click **Save** (or press Ctrl+S) to save a script on this computer; **Add to chart** saves it
too. A dot by the script's name marks changes not yet saved: the editor keeps them, across
restarts, until you save them. Click the script's name at the top of the editor to open another
script, start a new indicator or strategy, or rename or delete the one that is open.

Your scripts are also listed under **My scripts** in the **Indicators** dialog. Click one to add
it to the chart, star it to keep it at the top of the list, or use the buttons at the end of its
row to open it in the editor or delete it.

The indicators you add are saved with the layout like any other indicator, and their inputs show
in the indicator's settings dialog.

## How a script works

A script runs once over the whole chart, not once per bar. Every price series is an array,
oldest bar first, so `close[close.length - 1]` is the last bar's close. When new prices arrive,
Zentra runs the script again.

A script does three things:

1. Names itself with `indicator()`.
2. Declares its settings with `input()`.
3. Draws lines with `plot()`.

```js
indicator('EMA', { overlay: true });

const length = input('length', 20, { title: 'Length', min: 1 });

plot(ta.ema(close, length), 'EMA', { color: '#f0b90b', width: 2 });
```

## Price series

| Name | Value per bar |
| --- | --- |
| `open`, `high`, `low`, `close` | The bar's prices |
| `volume` | The bar's volume (0 when the market has none) |
| `time` | The bar's open time, in milliseconds since 1970 (UTC) |
| `hl2`, `hlc3`, `ohlc4` | `(high + low) / 2`, `(high + low + close) / 3`, `(open + high + low + close) / 4` |

A series you compute yourself is any array of numbers with one entry per bar. Use `null` or
`NaN` for a bar with no value: the line leaves a gap there.

## `indicator(title, options)`

| Option | Meaning | Default |
| --- | --- | --- |
| `overlay` | `true` draws on the price chart, `false` in a pane of its own | `true` |
| `precision` | Decimals shown for the indicator's values | the market's |

## `input(key, default, options)`

Returns the value the user set in the settings dialog, or `default`. `key` names the setting
and must be unique in the script. The default decides the kind of field:

| Default | Field |
| --- | --- |
| A whole number, such as `14` | A whole-number field |
| A decimal number, such as `2.5` | A number field |
| `true` or `false` | A checkbox |
| A string, such as `'close'` | A text field, or a dropdown with `options` |

| Option | Meaning |
| --- | --- |
| `title` | The label in the settings dialog (default: the key) |
| `min`, `max`, `step` | Limits for a number |
| `options` | An array of strings: makes a dropdown |
| `type: 'color'` | A color picker; the default is a color such as `'#2962ff'` |
| `group` | Puts the field under a heading |
| `tooltip` | Help text beside the field |

## `plot(values, title, options)`

Draws one series. `values` is an array with one entry per bar, or a single number for a
horizontal line. An array of `true` and `false` draws 1 and 0.

| Option | Values | Default |
| --- | --- | --- |
| `color` | Any CSS color | A color from the chart's palette |
| `width` | Line width in pixels | `1` |
| `style` | `line`, `area`, `step`, `histogram`, `columns`, `circles`, `cross` | `line` |
| `lineStyle` | `solid`, `dashed`, `dotted` | `solid` |

## `box(left, right, top, bottom, options)`

Draws a filled zone from bar `left` to bar `right` (bar indices, like `i` in a loop) between two
prices. Use it for gaps, ranges and order blocks.

| Option | Values | Default |
| --- | --- | --- |
| `color` | Fill color; use a transparent one, such as `rgba(8, 153, 129, 0.2)` | Light blue |
| `border` | Border color | No border |
| `text` | Text at the right edge of the zone | None |
| `textColor` | Text color | Follows the fill |

## `label(bar, price, text, options)`

Writes `text` at a bar and price.

| Option | Values | Default |
| --- | --- | --- |
| `style` | `up` (a tag under the price, pointing up), `down`, `left`, `right`, `none` (text only) | `none` |
| `color` | Tag color | No tag, text only |
| `textColor` | Text color | Follows the tag |
| `size` | `tiny`, `small`, `normal`, `large` | `small` |

A script draws at most 500 boxes and 500 labels; any past that are left out.

## The `ta` helpers

Each helper takes a series (or a number) and returns a series as long as the chart. The first
bars, before a full window of data, are `null`.

| Helper | Returns |
| --- | --- |
| `ta.sma(x, n)` | Simple moving average over `n` bars |
| `ta.ema(x, n)` | Exponential moving average |
| `ta.rma(x, n)` | Smoothed moving average (the one RSI and ATR use) |
| `ta.wma(x, n)` | Weighted moving average |
| `ta.stdev(x, n)` | Standard deviation |
| `ta.highest(x, n)`, `ta.lowest(x, n)` | Highest and lowest value over `n` bars |
| `ta.change(x, n = 1)` | `x` minus its value `n` bars back |
| `ta.rsi(x, n)` | Relative strength index, 0 to 100 |
| `ta.tr()` | True range of each bar |
| `ta.atr(n)` | Average true range |
| `ta.crossover(a, b)` | `true` on the bars where `a` rises above `b` |
| `ta.crossunder(a, b)` | `true` on the bars where `a` falls below `b` |

Anything else is plain JavaScript: loops, `if`, `Math`, your own functions. Arithmetic on a
`null` entry counts it as 0, so check for `null` before you combine series by hand.

## Examples

### RSI in its own pane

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
// The first bars have no average yet (null): keep them empty.
plot(basis.map((b, i) => (b == null ? null : b + mult * dev[i])), 'Upper', { color: '#787b86' });
plot(basis.map((b, i) => (b == null ? null : b - mult * dev[i])), 'Lower', { color: '#787b86' });
```

### A custom calculation with a loop

The distance of each close from its 50-bar EMA, in ATRs, as a histogram:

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

A script that starts with `strategy()` and calls `target()` trades: it backtests on the chart
and can run live. See [Algo trading](algo-trading.md).

## Errors

When a script fails, the Script tab shows the error and, when it can, marks the line it happened
on in the editor.
A script that runs for more than 5 seconds is stopped: look for a loop that never ends.

Scripts run apart from the chart, so a slow script never freezes Zentra. They read only the
chart's own symbol and timeframe.
