# Text

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5-minute chart, then implemented and smoke-tested in Vela.

## TradingView observations

- The favorite tooltip showed **Text** and no shortcut. Clicking the favorite activated Text.
- One click placed a text anchor and immediately opened an inline editor with the placeholder `Add text`. The label's top-left aligned with the clicked time and price.
- After typing `Vela test`, Escape closed the editor and kept both the content and drawing. A second Escape deselected it. Escape while the editor was empty and whether the tool stayed armed after placement were not tested.
- No separate rubber-band preview was observed before the click. The placement surface is one point; handle count and drag behavior were not tested.
- The Text settings tab showed a 22 px size by default with choices `8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40`. The color control displayed black, and the palette showed 80% opacity. Bold and italic controls were present. Background was checked, Border was unchecked, and Text wrap was unchecked. The settings dialog was canceled.
- Visibility showed Ticks, Seconds, Minutes, Hours, Days, Weeks, Months, and Ranges enabled. The displayed ranges were Seconds and Minutes 1–59, Hours 1–24, Days 1–366, Weeks 1–52, and Months 1–12. Settings were canceled without changing global defaults.
- The right-click menu listed Template, Visual order, Visibility on intervals, Object tree, Clone (`Ctrl`+drag), Copy (`Ctrl+C`), Anchor, Lock, Hide, Remove (`Del`), and Settings. The visual-order and interval submenus and floating toolbar actions were not explored. No order, template, lock, or visibility change was applied.

## Vela comparison and change

| Behavior | TradingView | Vela before | Change / remaining difference |
|---|---|---|---|
| Data and placement | One click; one time/price anchor; text starts at its top-left | `TextLabel` extends `PinnedLabel` with one time/price anchor | Existing anchor geometry is retained |
| Inline edit | Editor opens on placement; Escape commits typed Text | Text and Callout shared cancel-on-Escape behavior | Plain Text now commits on Escape; Callout remains cancelable |
| Default size | 22 px | 18 px (`large`) | Default is now 22 px |
| Size choices | 8–40 px fixed list shown above | Generic text-size schema | Text exposes the observed list |
| Appearance | Background on, Border off, Text wrap off; bold/italic and color controls | Generic text styling | Those Text-specific toggles and defaults are not implemented or verified |
| Visibility and menus | Multiple interval groups and object actions | Shared Vela drawing controls | Full interval, menu, and toolbar behavior remains unverified |

Implementation files: `src/core/drawings/types/TextLabel.ts` and `src/renderers/native/drawings/UserDrawingController.ts`.

## Verification and cleanup

- Added model coverage for the one-anchor geometry, 22 px default, and size choices, plus an inline-editor regression test for typing and Escape.
- Targeted tests passed: `test/drawings-annotations.test.ts` and `test/drawings-text-inline.test.ts` (11 tests). The full suite passed (245 files, 2,858 tests); typecheck, build, CSS lint, and targeted source ESLint passed. Unscoped `npm run lint` reports two generated binary JavaScript assets under `src-tauri/target`.
- Vela browser smoke repeated the observed click → type → Escape flow. The chart retained `Vela test`; its Object Tree row was individually removed. The tree returned to `MAIN CHART`, `BTCUSDT`, and `Volume`.
- TradingView's Text test object was individually deleted. The exact four-row baseline was rechecked: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. Existing visible annotations were left untouched.
- Screenshots were displayed during Computer Use but not saved to this repository. Capture DPI/scale was not revalidated; no pixel measurements are claimed.

## UNVERIFIED and Known gaps

- Selected and hovered handle shape, size, cursor, crosshair, body/handle dragging, edge crossing, minimum size, and draw order were not tested.
- Shift, Ctrl, and Alt behavior, magnet/snap state, preview behavior, zoom/pan anchoring, placement in future space or at chart edges, and visibility after timeframe changes were not tested.
- The floating drawing toolbar and each of its menus were not inspected. Context-menu submenus and the effects of Clone, Copy, Anchor, Lock, Hide, and Visual order remain unverified; alert and trading actions were not opened.
- Settings controls were observed but their effects were not toggled. Background, Border, Text wrap, color opacity, bold/italic, coordinate, and interval visibility behavior remain to be compared in Vela.
- Exact logical-pixel dimensions were not measured. The prior capture calibration was 1440×900 at 192 DPI / 200% scale, but it was not rechecked for this Text inspection.

## Suggested data model

Keep Text as a one-anchor drawing whose anchor stores chart time and price; store content and typography in its existing text-style fields. This matches Vela's `TextLabel`/`PinnedLabel` model and lets the projector preserve the anchor through chart zoom and pan. Add appearance toggles only when their drawing-level behavior is implemented and tested.
