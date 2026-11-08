# Vertical line

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5-minute chart, then implemented and smoke-tested in Vela.

## TradingView observations

- Favorite tooltip: **Vertical line**. No shortcut was shown. The drawing tool became active from the favorite toolbar.
- One click placed a vertical line at that bar's time, spanning the full plot height. The line showed a date/time label on the bottom time axis. Escape after placement cleared the selection/tool state but left the drawing; one-shot behavior is inferred because the active state was not inspected between clicks.
- The selected line had one square handle at the bottom of the line. Dragging the handle changed its time; dragging the body translated the time. Price does not affect the line's horizontal position.
- Style showed **Extend** and **Time label** checked, with a 1 px line. Text controls showed 14 px, bold/italic toggles, Middle/Center alignment, and vertical orientation. Settings were canceled.
- Coordinates showed `#1 (bar)` = 336. Visibility controls covered Ticks; Seconds 1–59; Minutes 1–59; Hours 1–24; Days 1–366; Weeks 1–52; Months 1–12; and Ranges.
- More exposed Visual order (Bring to front, Send to back, Bring forward, Send backward), interval visibility, Clone (`Ctrl`+drag), Copy (`Ctrl+C`), and Hide. The context menu also listed Add alert on vertical line, Template, Object tree, Lock, Remove (`Del`), and Settings. Alert, clone/copy, lock, and hide were not activated.

## Vela comparison and change

| Behavior | TradingView | Vela before | Change / remaining difference |
|---|---|---|---|
| Geometry and placement | One click; one time anchor; full plot height | One time anchor; full plot height | Existing placement retained; test confirms first click finalizes and preserves the clicked time |
| Handle | One square at the bottom | Handle followed the clicked price | Handle now sits at the plot bottom; Vela's shared handle is not square |
| Stroke | Test line used 1 px solid | 2 px solid default | Registry default is now 1 px solid |
| Time label | Enabled; appears in the bottom time-axis gutter | No label toggle or time tag | Added persisted `showTimeLabel` and paints the anchor time using chart timezone/cadence; Vela currently paints it inside the plot, and its setting label is “Show date” |
| Coordinates / visibility | Bar coordinate and multiple interval ranges | Generic coordinate / timeframe controls | Shared Vela controls remain; full interval-range parity is not implemented |
| Menus / toolbar | Drawing-specific actions and interval visibility | Shared Vela controls | Full parity remains unimplemented |

Implementation files: `src/core/drawings/types/VerticalLine.ts`, `src/core/drawings/registry.ts`, `src/core/drawings/geometry.ts`, `src/renderers/native/drawings/Projector.ts`, `src/renderers/native/NativeRenderer.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`.

## Verification and cleanup

- Added serialization/schema, painter label toggle, and one-click placement tests.
- Targeted tests passed: `test/drawings-lines.test.ts`, `test/drawings-interaction.test.ts`, and `test/drawings-painter.test.ts` (114 tests). Typecheck and targeted source ESLint passed.
- Vela UI smoke placed a Vertical Line, checked its 1 px setting and enabled time-label control, canceled settings, then removed only that test drawing. The Object Tree returned to `MAIN CHART`, `BTCUSDT`, and `Volume`.
- TradingView's fresh baseline was four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. The test line was removed individually; these exact four rows were rechecked. Existing chart annotations were left untouched.
- Computer Use screenshots were visible during inspection, but no PNG was available in Downloads to persist here. Current capture DPI/scale was not calibrated; no pixel measurements are claimed.

## UNVERIFIED and Known gaps

- Rubber-band preview, hover cursor, crosshair, Shift/Ctrl/Alt behavior, magnet/snap state, exact handle dimensions, click direction, plot-edge placement, and behavior in future space were not tested.
- Pan/zoom anchoring and visibility after timeframe changes were not tested. The coordinate bar index was observed, but no timeframe switch was made.
- Escape was checked only after placement; behavior while the tool is armed remains unverified.
- Settings controls were inspected but their effects were not exhaustively toggled. Remaining floating-toolbar submenus and context actions were not exercised. Alert was not opened.
- Vela's time tag is inside the plot instead of in the time-axis gutter; its shared circular handle and “Show date” label also differ from TradingView. Display DPI/scale was not revalidated, and screenshots were not persisted.
