# Fib retracement — TradingView behavior notes

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5m. Capture was 1440×900 px at 192 DPI / 200% Windows scale, so screenshot pixels convert to logical pixels at 0.5×. Screenshot bytes were not persisted to the repository.

## Identity and placement

- Tooltip name: **Fib retracement**. No shortcut was shown.
- Two anchors; placed with click → click. The tool returned to idle after completion. The exact Escape behavior and rubber-band preview were not captured.
- Recorded anchors: #1 price 27267.63 / bar 301; #2 price 27183.37 / bar 309. The two circular endpoint handles measured about 12 capture px (6 logical px).
- The object uses time/price anchors; pixels should be derived from chart scales.

## Selection, menus, and visibility

- The object's context menu exposed: Add alert on Fib retracement, Template, Visual order, Visibility on intervals, Object tree, Clone (Ctrl+drag), Copy (Ctrl+C), Lock, Hide, Remove (Del), and Settings. The alert dialog was not opened.
- Visual order listed Bring to front, Send to back, Bring forward, and Send backward; some items were disabled. No ordering action was activated.
- Visibility choices included current interval and above, below, only, and all. No visibility action or timeframe change was tested.
- Floating toolbar order observed: Templates, line color, line width, settings, alert, lock, remove, and More. The toolbar submenus were not exhaustively explored.

## Settings observed

The settings dialog was closed with **Cancel**. The levels, alignment, and colors looked customized for this saved layout; these observations are not treated as product defaults.

| Tab / section | Observed controls and values |
| --- | --- |
| Style | Trend line unchecked; Extend = Don't extend, with left/right options. Enabled levels were 0, 0.25, 0.5, 0.618, 0.705, about 0.79, and 1. Background, Reverse, and Prices unchecked; Levels checked. Display = Values; label alignment Right/Middle; text alignment Center/Middle; font size 12. Log-scale checkbox unchecked. |
| Coordinates | #1: price 27267.63 / bar 301. #2: price 27183.37 / bar 309. |
| Visibility | All intervals checked. Ticks, seconds, minutes, hours, days, weeks, months, and ranges were available. Ranges shown: seconds 1–59, minutes 1–59, hours 1–24, days 1–366, weeks 1–52, months 1–12. |

The saved layout’s level set differs from Vela’s Classic preset and may be user-specific. Do not change it as a default.

## Vela comparison

| Behavior | TradingView | Vela before this change | Difference / action |
| --- | --- | --- | --- |
| Placement and anchors | Two-click, two-anchor retracement; time/price coordinates | `FibRetracement` already uses two time/price anchors and level lines | Existing model reused. Broader interaction parity remains unverified. |
| Log-price levels | Style includes an unchecked “Fib levels based on log scale” setting | No corresponding setting; levels were linear | Added a per-drawing setting, serialization, and logarithmic interpolation for positive prices. Non-positive anchor prices retain linear interpolation. |
| Settings and toolbar | Drawing-specific toolbar, interval visibility, and menus listed above | Existing generic drawing toolbar/settings cover only part of these controls | Full toolbar, submenu, context-menu, visibility, and settings parity remain open. |
| Level defaults | Observed values were customized in the saved TV layout | Vela's Classic preset has its own enabled ratios | Kept Vela presets unchanged; no assumption that saved TV values are global defaults. |

In the Vela app, the log-scale checkbox was initially unchecked; it was toggled on for a UI check and the dialog was canceled. The Fib test object was individually removed with its drawing toolbar. Object Tree returned to its baseline: `MAIN CHART`, `BTCUSDT`, and `Volume`, with no drawing rows.

## UNVERIFIED and Known gaps

- Escape while placing, preview geometry, all anchor/handle and body drags, hover cursors, selection guides, opposite-edge crossing, Delete, double-click, and right-click actions beyond the recorded menu.
- Shift/Ctrl/Alt behavior, magnet/snap state, zoom/pan anchoring, future-space and chart-edge placement, and timeframe visibility.
- Exact pixels for other handles, minimum size, every floating-toolbar submenu, full settings ranges/effects, and whether the log checkbox changes levels as expected in a rendered Vela chart.
- Screenshots were visible during Computer Use but could not be saved as repository artifacts.
