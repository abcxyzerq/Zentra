# Horizontal line

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5-minute chart, then implemented and smoke-tested in Vela.

## TradingView observations

- Favorite tooltip: **Horizontal line**. No shortcut was shown.
- One click places the line at the current price across the plot. The Object Tree names it `Horizontal line`; a selected line has one square handle at its time/price anchor.
- Dragging the handle changes its price; dragging the body vertically also changes its price. One attempt too close to the price scale changed the chart scale instead, so that was a mis-target, not a line behavior.
- The Properties dialog's Style tab showed a checked **Price label** control, a line color swatch, and a line preview. The dialog was canceled.
- Coordinates showed one price value (`26,539.23`) for this test. Text controls showed 12 px, bold/italic toggles, and Middle/Center alignment. Visibility offered Ticks; Seconds 1–59; Minutes 1–59; Hours 1–24; Days 1–366; Weeks 1–52; Months 1–12; and Ranges.
- The style palette showed 100% opacity, four widths, and Solid/Dashed/Dotted styles; the test line used 1 px. Defaults here reflect the inspected drawing, not a claim about every workspace's saved defaults.
- The floating toolbar exposed color, text color, line style/width, settings, alert, lock, remove, and More. The alert action was not opened. More included visual order, interval visibility, Clone (`Ctrl`+drag), Copy (`Ctrl+C`), and Hide. The context menu included Add alert on horizontal line, Template, visual order, interval visibility, Object tree, Clone, Copy, Lock, Hide, Remove (`Del`), and Settings. No alert was created.
- Interval choices included Current interval and above, Current interval and below, Current interval only, and All intervals.
- Escape was sent after canceling settings; whether it disarmed an already placed line tool was not conclusively established.

## Vela comparison and change

| Behavior | TradingView | Vela before | Change / remaining difference |
|---|---|---|---|
| Geometry | One price anchor; horizontal across plot | One price anchor; horizontal across plot | Existing model, hit test, and handle reused |
| Default stroke | Test drawing used 1 px solid | 2 px dashed | Registry default is now 1 px solid |
| Price tag | Price label enabled in Style | No toggle or tag | Added persisted `showPriceLabel` and a theme-colored tag at the plot's right edge |
| Coordinates and visibility | Price coordinate and interval controls | Generic coordinate/timeframe controls | Existing shared settings retained; full interval parity not verified |
| Menus and toolbar | Drawing-specific controls and actions | Shared Vela controls | Full parity remains unimplemented |

Files changed: `src/core/drawings/types/HorizontalLine.ts`, `src/core/drawings/registry.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`.

The price label is currently painted inside the plot at its right edge. TradingView places the label in the price-scale gutter; matching that axis integration remains a known gap.

## Verification and cleanup

- Added model serialization/schema and painter toggle tests.
- `npm test -- test/drawings-model.test.ts test/drawings-painter.test.ts test/drawings-interaction.test.ts`: 118 passed.
- `npm run typecheck` and targeted ESLint for the three changed source files passed.
- Vela UI smoke: placed one Horizontal Line, confirmed its 1 px style and price tag, opened settings and canceled, then deleted only the test drawing. Vela's Object Tree returned to `MAIN CHART`, `BTCUSDT`, and `Volume`.
- TradingView fresh baseline was four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`. The test line was removed individually and those exact four rows were rechecked.
- UI screenshots were shown by Computer Use but their image bytes were not persisted in this repository. The current capture's DPI/scale was not revalidated, so no pixel measurements are claimed.

## UNVERIFIED and Known gaps

- Shift/Ctrl/Alt behavior, magnet state, snap, preview details, crosshair, hover cursor, exact handle dimensions, drag in all directions, opposite-edge behavior, future-space placement, pan/zoom anchoring, and timeframe changes were not tested.
- Escape behavior after arming the tool was not conclusively verified.
- The full settings control ranges/effects, toolbar submenus, context-menu actions, lock state, and visibility changes were not exhaustively tested. Trading/alert actions were left untouched.
- The Vela tag is drawn within the plot rather than integrated with the right price axis; exact text formatting and overlap/clipping behavior can differ.
- Pixel sizes cannot be compared until display DPI/scale is calibrated for the current capture.
