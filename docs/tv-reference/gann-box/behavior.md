# Gann Box (#14)

## Source and identity

- TradingView Desktop 3.5.0.8375; `BLACKBULL:NAS100`, 5-minute interval.
- Favorite tooltip: **Gann box**. No shortcut appeared in the tooltip.
- The latest continuation capture was 1180×810 image px. DPI/scale was not rechecked, so no logical-pixel measurements are reported. The earlier 192 DPI / 200% calibration is not assumed to apply to this capture.
- TradingView screenshots were observed through Computer Use but could not be saved into this repo.

## Drawing gesture and geometry

| Behavior | TradingView observation | Vela implementation |
| --- | --- | --- |
| Placement | Two clicks. First click sets an anchor and crosshair; second completes the Gann Box and exits the tool. An Escape during an unfinished preview canceled it; Escape after completion deselected the object. | `GannBox` uses the shared two-anchor `click` placement flow. |
| Sample anchors | Point 1: price 26837.47, bar 303. Point 2: price 26962.85, bar 310. | Anchors are stored as time/price points. |
| Default price levels | 0, 0.25, 0.5, 0.75, and 1 enabled; 0.382 and 0.618 disabled. | Same enabled state; each level remains editable. |
| Default time levels | Only 0 and 1 enabled. | Independent `timeEnabled` flags; defaults match the two boundary lines. |
| Diagonals / Angles | Angles unchecked by default. The selected shape showed four corner handles. | Angles are off by default and add the two corner diagonals when enabled. Four corner handles map to the two data anchors. |
| Labels | Left, Right, Top, and Bottom labels were checked. | The painter renders labels at both ends of each enabled price/time line, with independent toggles. |
| Fill | Price and Time Background were unchecked. | No fill is painted by default. Background controls/fills are not implemented. |
| Line width | Floating toolbar showed 2 px; choices were 1, 2, 3, and 4 px. | Factory default is 2 px; toolbar supports 1–4 px. The smoke chart initially had a remembered 1 px setting from the first test, so its temporary drawing was reset to factory settings before cleanup. |

## Settings and menus

- Style settings exposed Price levels and Time levels; Price level defaults were 0, .25, .5, .75, 1 on and .382/.618 off. Time defaults were 0 and 1 on with intermediate levels off.
- Left labels, Right labels, Top labels, Bottom labels, Price Background, Time Background, Angles, Reverse, and Use one color were visible. Angles, both backgrounds, and Reverse were unchecked. Use one color's selected state and effect were not verified.
- The line-width control offered 1–4 px. Settings were canceled; no template or default was saved.
- Visibility: Ticks, Seconds, Minutes, Hours, Days, Weeks, Months, and Ranges were checked. Numeric controls showed Seconds 1–59, Minutes 1–59, Hours 1–24, Days 1–366, Weeks 1–52, Months 1–12; Ranges had only its checkbox.
- Right-click menu: Template, Visual order, Visibility on intervals, Object tree, Clone (`Ctrl`+drag), Copy (`Ctrl+C`), Lock, Hide, Remove (`Del`), Settings. Visual order offered Bring to front, Send to back, Bring forward, Send backward. Interval visibility offered Current interval and above, Current interval and below, Current interval only, and All intervals.
- Floating More menu exposed Visual order, Visibility on intervals, Clone, Copy, and Hide. Menu actions were inspected but not executed.
- Lock, Hide, Clone, Copy, reverse, backgrounds, Use one color, and Save Drawing Template were not applied.

## Vela comparison and changes

Vela already registered `gannbox` in `src/core/drawings/registry.ts` and rendered it through `FibRatios`. Before this change, it enabled every price and time subdivision by default, always drew two diagonals, labeled only the left price edge, exposed only two handles, and used a 1 px factory width.

Updated `src/core/drawings/types/GannBox.ts` to match the observed enabled price/time levels, label placement, and off-by-default angles; added four corner handles, independent time-level checkboxes, and label/angle controls. `FibRatios` now preserves the optional time-level flag during serialization. `DrawingPainter` paints the secondary edge labels. The Gann Box factory line width is 2 px.

Vela smoke test placed the tool with two clicks, showed both-edge price labels and four corner handles, and opened the Gann Box settings to confirm the level defaults. The first smoke drawing inherited the old 1 px factory width and Vela remembered it for that tool; its temporary drawing was reset to the new 2 px factory default, which cleared the remembered override. Only the temporary Gann Box was then removed. Vela's Object Tree returned to its exact baseline: `MAIN CHART`, `BTCUSDT`, `Volume`.

## Verification

- Geometry, hit-test/handle, serialization, painter, and settings-panel tests: 56 passed across `test/drawings-gann.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-settings-panel.test.ts`.
- `npm run typecheck`: passed.
- `npm run build`: passed. tsup emitted unused external-import warnings in generated bundles, with no build failure.
- `git diff --check` on touched source/test files: passed.
- TradingView cleanup: the test Gann Box was individually removed; Object Tree returned to `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`.

## UNVERIFIED and Known gaps

- Dragging each TradingView handle, dragging the body, handle hover/drag cursors, crosshair states, and resize behavior across the opposite edge were not tested. Vela handle-axis mapping is implemented from the four observed corner positions but was not visually drag-tested.
- Shift/Ctrl/Alt, magnet/snap state, zoom/pan anchoring, visibility after changing timeframe, placement at the plot edge or in future space, and minimum-size behavior remain unverified.
- Background fills, Reverse, Use one color state/effect, per-level color behavior, and exact label sizing/placement were not fully tested. Vela has no Price/Time Background or Reverse controls.
- Context-menu and floating-toolbar entries were observed, but clone/copy/lock/hide/order actions were not executed. Full toolbar parity is incomplete.
- No DPI-normalized pixel measurements or saved TradingView/Vela screenshot files are available.
