# Long position — TradingView behavior notes

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5m. Capture: 1440×900 px, window DPI 192, Windows scale 200%; screenshot pixels convert to logical pixels at 0.5×. Screenshot bytes were not persisted.

## Identity and placement

- Favorite tooltip: **Long position**. No shortcut was shown.
- One click on empty chart space created and finalized a position. The tool did not remain in placement mode; Escape did not leave a draft.
- The selected box was about 100×129 capture px (roughly 50×64.5 logical px). Selected geometry showed target, entry, and stop handles along the left edge, plus an entry-level handle at the right edge for time width. The exact handle diameter was not measured.
- Coordinates are based on chart time and price; the pixel rectangle changes with chart scale. Shift/Ctrl/Alt, rubber-band preview, all directions, snap state, and future-space placement were not tested.

## Selection, toolbar, and menus

- Hover and body/handle cursor states, guide lines, layer ordering, dragging each handle/body, opposite-edge crossing, Delete, double-click, and the right-click context menu were not exhaustively tested.
- Selected drawing toolbar controls, in observed order: Templates, Text color, Profit background color, Stop background color, Create limit order, Settings, Remove, More.
- More exposed Visual order (`Bring to front`, `Send to back`, `Bring forward`, `Send backward`), Visibility on intervals (`Current interval and above`, `Current interval and below`, `Current interval only`, `All intervals`), `Clone Ctrl+Drag`, `Copy Ctrl+C`, `Reverse`, and `Hide`. Some visual-order choices were disabled.
- Templates listed `Save Drawing Template As…`, `Apply Default Drawing Template`, `2R`, and `4R`. No template was saved or applied.
- `Create limit order` opened an order ticket which was closed without pressing Buy, Sell, or Trade. No order or alert was submitted.

## Settings observed

The dialog was closed with **Cancel**. Values below were observed; account and layout values may be user-specific.

| Tab / section | Observed controls and values |
| --- | --- |
| Inputs | Account size 1000 (unit Default); Lot size 1; Risk 25%; entry 27202.10; leverage 10000; target and stop offsets 6059 ticks / 60.59 price; quantity precision Default. |
| Style | Price labels checked; stats fields included TP price offset, Risk/reward ratio, and SL price offset; Compact stats mode checked; Always show stats unchecked; font size 12. |
| Visibility | Ticks, seconds, minutes, hours, days, weeks, months, and ranges checked. Ranges shown: seconds 1–59, minutes 1–59, hours 1–24, days 1–366, weeks 1–52, months 1–12. |

Colors reflected the user's theme. No settings were changed or saved. The UI inspection did not capture every control range or each style effect.

## Vela comparison

| Behavior | TradingView | Vela before this change | Difference / action |
| --- | --- | --- | --- |
| Placement | One click creates the default position | `PositionTool` expected entry + target (two clicks) | Changed placement schema to one anchor and creates the levels in `onPlaced()`. |
| New geometry | Equal target/stop offset; about 50×64.5 logical px in the observed layout | 2:1 reward/risk, about 150 px width, 64 px reward offset, and 32 px stop offset | Default R:R changed to 1:1; dimensions now approximate the observation at 50 px width and 32 px on each side. |
| Handles | Three price levels at the left edge and a right-edge time-width handle | Three anchor handles only | Added an explicit width handle and position-specific drag mapping. Existing anchors remain time/price data. |
| Inputs defaults | Observed account size 1000 and risk 25% | 10,000 and 1% | Updated to the observed values; treat these as observed account/layout values, not universal TradingView defaults. |
| Settings and chrome | Position-specific inputs/style/visibility, toolbar, and More menu described above | Existing position settings and generic drawing toolbar, without complete parity | Existing architecture reused; full control, submenu, context-menu, and interval-visibility parity remains open. |

Implementation is in `src/core/drawings/types/PositionTool.ts`; targeted tests cover one-click placement, 1:1 geometry, the four handles, and existing position calculations. This continuation passed `npm run typecheck` and both targeted drawing test files (79 tests total).

## Vela UI verification and cleanup

Vela's Object Tree showed its baseline rows `MAIN CHART`, `BTCUSDT`, and `Volume`. The Measurements flyout could not be opened in this session; no position drawing was created in Vela, and its visual parity remains unverified. TradingView's test position was individually removed, restoring the fresh four-row TradingView baseline: chart, `AA-VP`, `SMT³`, and `indexlibraryy`. Existing chart annotations were left untouched.

## UNVERIFIED and Known gaps

- TradingView handle/body drag mapping, hover cursors, crosshair guides, object layer ordering, opposite-edge crossing, Delete, double-click, and the right-click context menu.
- Shift/Ctrl/Alt effects, magnet/snap, zoom/pan anchoring, future-space/chart-edge behavior, minimum dimensions, and timeframe visibility.
- Full floating-toolbar submenus, settings control ranges/effects, and exact handle measurements.
- Vela app placement/selection rendering and visual comparison could not be completed because the Measurements flyout did not open.
- Screenshots were displayed during Computer Use but not written to this repository.
