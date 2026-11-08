# Short position — TradingView behavior notes

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on BLACKBULL:NAS100, 5m. Window DPI 192, Windows scale 200%; convert screenshot pixels to logical pixels at 0.5×. Screenshot bytes were displayed through Computer Use but not persisted.

## Identity and placement

- Favorite tooltip: **Short position**. No shortcut was shown. The Forecasting and measurement tool group highlighted after selecting it.
- One click on an empty chart finalized a selected short position. The target landed below entry and the stop above it, with equal initial offsets (R:R 1). The drawing showed a 60.59 price offset on both sides.
- The observed input values were account size 1000 (unit Default), lot size 1, risk 25%, entry 27248.90, leverage 10000, target 6059 ticks / 27188.31, stop 6059 ticks / 27309.49, and quantity precision Default. These are values from this account and chart, not universal defaults.
- The selected box was about 101×130 capture px, approximately 50.5×65 logical px at 200% scale. Three price handles sat along the left edge; a fourth handle at the entry level controlled the right-edge time width. Handle diameter was not measured. Dashed price/time guides were visible while selected.
- A rubber-band preview, Escape after placement, post-placement tool-active state, click/drag direction variants, keyboard modifiers, magnet/snap, zoom/pan anchoring, future-space placement, and timeframe changes were not tested.

## Selection, toolbar, and menus

- Hover/body/handle cursors, individual handle and body drags, crossing the opposite edge, Delete, double-click, right-click menu, and exact layer behavior remain unverified.
- The selected drawing toolbar showed, in order: Templates, Text color, Profit background color, Stop background color, Create limit order, Settings, Remove, More.
- Text color opened a palette containing swatches, Add custom color, and opacity at 100%. No color or opacity was changed. Profit/stop color palettes were not inspected.
- More exposed:
  - Visual order: Bring to front, Send to back, Bring forward, Send backward. In this state, Bring to front and Bring forward were enabled; the other two were disabled.
  - Visibility on intervals: Current interval and above, Current interval and below, Current interval only, All intervals.
  - Clone Ctrl+Drag, Copy Ctrl+C, Reverse, and Hide.
- Reverse changed the selected Short position into a Long position, flipped the shaded risk/reward geometry, and produced the undo action “Undo reverse short position.” Other More actions were not activated.
- The settings dialog was closed with **Cancel**. No account/global preference was changed or saved.

## Settings observed

| Tab / section | Observed controls and values |
| --- | --- |
| Inputs | Account size 1000 (unit Default); lot size 1; risk 25%; entry 27248.90; leverage 10000; profit 6059 ticks / 27188.31; stop 6059 ticks / 27309.49; quantity precision Default. |
| Style | Lines, Stop color, Target color, Text color; font 12; Price labels checked; stats included TP price offset, R:R, and SL price offset; Compact stats checked; Always show stats unchecked. |
| Visibility | Ticks, seconds, minutes, hours, days, weeks, months, and ranges checked. Shown ranges: seconds 1–59, minutes 1–59, hours 1–24, days 1–366, weeks 1–52, months 1–12. |

The full control ranges and every setting effect were not tested. The dialog was canceled; settings remain unchanged.

## Vela comparison

| Behavior | TradingView | Vela before this change | Difference / action |
| --- | --- | --- | --- |
| Tool identity | Separate Short position favorite | One position tool whose direction follows anchor geometry | Added a separate shortposition registry/tool key while reusing PositionTool geometry and controls. |
| Placement | One click creates a 1:1 short setup with stop above and target below entry | No dedicated Short entry; position creation used the Long default geometry | ShortPositionTool creates the initial levels in the short direction. |
| Persistence | Drawing remains a position object with time/price anchors | Shared position model | Serialized type stays shortposition; anchors remain time/price data. |
| Menus and settings | More, color palette, Inputs, Style, and Visibility observed above | Generic position settings and drawing toolbar | Full UI parity and all menu/control effects remain incomplete. |

The implementation is in src/core/drawings/types/PositionTool.ts, with its separate key registered in src/core/drawings/registry.ts and exposed in the Measurements flyout. A one-click Vela smoke test created a selected Short Position, showed the drawing toolbar and Object Tree row, and was removed individually. The test was placed near the right plot edge; its labels and handles crowded the price scale, so edge parity remains unverified. Targeted tests cover one-click short placement, stop/target direction, and serialization.

## Cleanup

The first Short test was individually removed. A second test was reversed to Long through More, then removed through its own floating-toolbar Remove control. The Object Tree returned to the fresh baseline of four rows: NAS100 · BlackBull Markets, 5; AA-VP; SMT³; indexlibraryy. No user drawing or indicator was removed.

## UNVERIFIED and Known gaps

- Vela UI placement/selection was smoke-tested once near the right plot edge; a full geometry and visual comparison against TradingView remains incomplete.
- Hover cursors, handle/body drag mapping, crosshair state, opposite-edge crossing, Delete, double-click, right-click menu, layer changes, and exact handle size.
- Shift/Ctrl/Alt behavior, magnet/snap state, zoom/pan, timeframe visibility changes, chart-edge/future-space placement, and minimum dimensions.
- The remaining floating-toolbar submenus and all color palettes except Text color; the complete settings control ranges and effects.
- Vela Object Tree returned to MAIN CHART, BTCUSDT, Volume after cleanup. TradingView Object Tree returned to its four-row baseline.
- Screenshot files were not saved under docs/tv-reference/short-position/ because Computer Use returned images for display but no persisted file path.
