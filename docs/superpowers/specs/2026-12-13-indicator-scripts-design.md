# Indicator scripts in Zentra — design

## Intent

Let Zentra users write their own indicators in JavaScript from a tab in the right sidebar, and
give them a short guide to the script API. Zentra today runs only built-in indicators.

## Goals

- A **Script** side panel: a list of saved scripts, a code editor, one **Add to chart** button
  that adds the script to the chart in front, or updates it there when it is already on it,
  and an error line.
- A `js` scripting engine behind Vela's `ScriptingEngine` port, registered as a default engine
  so every tab and pop-out runs scripts, and saved layouts reload them.
- A user guide: `desktop/docs/indicator-scripts.md`.

## Non-goals

- Pine Script (AGPL engine, banned by the lint ACL).
- Drawings, labels, fills, alerts, strategies and multi-timeframe data in scripts.
- An editor with syntax highlighting or autocompletion: a plain monospace text area.

## Approaches

1. **JavaScript in a Web Worker (picked).** The user writes plain JS over whole-series arrays
   with `indicator()`, `input()`, `plot()` and a `ta` helper library. Most expressive; the
   worker keeps a broken script or an endless loop from freezing the app (timeout, then the
   worker is replaced).
2. A line-based DSL (the playground's demo engine). Safe and small, but no variables, branches
   or loops.

## The script API

Series are arrays, oldest bar first: `open high low close volume time hl2 hlc3 ohlc4`.

- `indicator(title, { overlay, precision })`
- `input(key, defval, { title, min, max, step, options, type })` returns the value; the type
  follows `defval` (integer, float, bool, string; `options` makes a dropdown; `type: 'color'`).
- `plot(values, title, { color, width, style, lineStyle })`, where `values` is an array or a
  number and `style` is one of `line area step histogram columns circles cross`.
- `ta.sma ema rma wma rsi stdev highest lowest change tr atr crossover crossunder`.

`prepare` runs the script on empty series to read its title, inputs and overlay; a runtime
error there is ignored (it surfaces on the real run), a syntax error fails the add.

## Execution

One worker per chart, one request at a time, 5 s per run. A session recomputes the whole
series on each live tick; ticks that arrive during a run collapse into one re-run.
