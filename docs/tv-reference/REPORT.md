# TradingView Drawing Reference Report

Status: **COMPLETE WITH GAPS — all 14 favorite tools were inventoried; every tool remains PARTIAL because full behavioral parity was not verified.**

## Object Tree

The original recorded baseline contained five rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`, and one `Rectangle`.

The earlier inspection showed six rows, including two `Rectangle` rows, so work stopped before starting Fib retracement. After the user cleared the Object Tree, TradingView was raised and the current list was verified as four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. This became the fresh baseline for the remaining tools; the Gann Box test was individually removed and the same four rows were verified again.

**Original five-row baseline restored: No. Fresh four-row TradingView resume baseline verified after Gann Box cleanup: Yes.** Other annotations remain visible on the chart and were not touched. Vela returned to its baseline (`MAIN CHART`, `BTCUSDT`, `Volume`) after the Gann Box smoke test.

## Tool status

| # | Tool | Status | Commit / implementation | Tests and gaps |
| --- | --- | --- | --- | --- |
| 1 | Trendline | PARTIAL | `efd67a7` — `feat(drawing): trendline match TradingView behavior` | Trendline extension test added. Stats, middle point, price labels, context menu, interval visibility, snapping, modifiers, zoom/pan, and several edge cases remain incomplete or unverified. |
| 2 | Rectangle | PARTIAL | `2c86624` — `feat(drawing): rectangle match TradingView behavior` | Added click-move-click and drag placement, dashed midpoint, left/right extensions, and geometry/interaction tests. Targeted drawing tests passed; full suite passed with four workers (2,837 tests). Handle/body dragging, context menu, modifier/snap behavior, interval visibility, and full toolbar/settings parity remain unverified. |
| 3 | Fib retracement | PARTIAL | `feat(drawing): fib retracement match TradingView behavior` | Targeted tests pass. Interaction, toolbar, menu, visibility, and rendered Vela log-scale parity remain incomplete; see `fib-retracement/behavior.md`. |
| 4 | Long position | PARTIAL | `feat(drawing): long position match TradingView behavior` | One-click placement, default geometry, risk/account defaults, and four handles updated with targeted tests. Vela visual smoke test and several TradingView interactions remain unverified; see `long-position/behavior.md`. |
| 5 | Short position | PARTIAL | `feat(drawing): short position match TradingView behavior` | Added a distinct `shortposition` key backed by `PositionTool`; one-click geometry places target below and stop above entry. Targeted tests pass (81 drawing tests). TradingView More, Reverse, and Text color were observed; Vela one-click smoke test passed, but edge parity and several TradingView states remain unverified; see `short-position/behavior.md`. |
| 6 | Path | PARTIAL | `feat(drawing): path match TradingView behavior` | Added endpoint arrow settings and painter behavior; geometry, hit-test, serialization, painter, and placement tests added. Vela UI smoke confirmed Path placement, selected toolbar with 2 px width, terminal arrow, and cleanup. TradingView marker menus, UI parity, interactions, and several settings remain unverified; see `path/behavior.md`. |
| 7 | Price label | PARTIAL | `e571f9a` — `feat(drawing): price label match TradingView behavior` | Added the 8–40 px size ladder and corrected tag hit bounds; 34 targeted tests and typecheck pass. Vela smoke selected 18 px and restored its baseline. Drawing menu, interval, coordinate, and drag parity remain incomplete; see `price-label/behavior.md`. |
| 8 | Anchored volume profile | PARTIAL | `feat(drawing): anchored volume profile match TradingView behavior` | One-anchor data range, right placement, one handle, defaults, settings, serialization, and toolbar registration tested. Vela UI placement/defaults confirmed and test drawing removed; full suite (2,850 tests), build, typecheck, i18n, CSS lint, and source lint passed. Lower-timeframe accuracy, Ticks Per Row, scale labels, and full settings/menu/drag parity remain incomplete; see `anchored-volume-profile/behavior.md`. |
| 9 | Fixed range volume profile | PARTIAL | `b7cecdb` — `feat(drawing): fixed range volume profile match TradingView behavior` | OHLCV approximation and several interaction/settings gaps remain; see `fixed-range-volume-profile/behavior.md`. |
| 10 | Brush | PARTIAL | `feat(drawing): brush match TradingView behavior` | Added rounded continuous painting and endpoint handles; 37 targeted tests and typecheck pass. Vela UI smoke verified placement, endpoint/body drag, and cleanup. TradingView drawing/handle gestures, curved previews, full settings, and interval visibility remain incomplete; see `brush/behavior.md`. |
| 11 | Horizontal line | PARTIAL | `feat(drawing): horizontal line match TradingView behavior` | One-price-anchor geometry reused; 1 px solid default and optional price tag added with model/painter tests. 118 targeted tests, typecheck, and source ESLint passed. Right-axis tag placement and many interaction/settings states remain unverified; see `horizontal-line/behavior.md`. |
| 12 | Vertical line | PARTIAL | `feat(drawing): vertical line match TradingView behavior` | One-click time anchor, 1 px default, bottom handle, and persisted time label implemented; 114 targeted tests, typecheck, source ESLint, and Vela smoke passed. Axis placement, handle shape, modifiers, snap, visibility, and menu parity remain incomplete; see `vertical-line/behavior.md`. |
| 13 | Text | PARTIAL | `feat(drawing): text match TradingView behavior` | 11 targeted tests passed; Vela smoke confirmed Escape keeps the entered label and cleanup restored its tree. Background, Border, wrap, toolbar, dragging, snap, and visibility parity remain incomplete; see `text/behavior.md`. |
| 14 | Gann box | PARTIAL | `feat(drawing): gann box match TradingView behavior` | Matched the observed default level visibility, four corner handles, edge labels, off-by-default angles, and 2 px factory width. 56 targeted tests, typecheck, build, and Vela smoke passed. Background fills, Reverse, Use one color, drag/cursor/modifier/snap/timeframe behavior, and full menu parity remain incomplete; see `gann-box/behavior.md`. |

## Files and verification

- Rectangle implementation: `src/core/drawings/registry.ts`, `src/core/drawings/types/Box.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, and English message catalog files.
- Rectangle tests: `test/drawings-box-handles.test.ts`, `test/drawings-interaction.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-model.test.ts`.
- Fib retracement implementation: `src/core/drawings/types/FibRetracement.ts`, `src/renderers/native/drawings/DrawingSettingsPanel.ts`, and locale catalogs.
- Fib tests: `test/drawings-fib.test.ts` and `test/drawings-settings-panel.test.ts`.
- Long position implementation: `src/core/drawings/types/PositionTool.ts`.
- Long position tests: `test/drawings-interaction.test.ts` and `test/drawings-measure.test.ts`.
- Short position implementation: `src/core/drawings/Drawing.ts`, `src/core/drawings/toolbar.ts`, `src/core/drawings/registry.ts`, `src/core/drawings/types/PositionTool.ts`, and locale catalogs.
- Short position tests: `test/drawings-interaction.test.ts` and `test/drawings-measure.test.ts`.
- Path implementation: `src/core/drawings/types/Path.ts`, `src/core/drawings/registry.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`; shared geometry/input remain in `PathDrawing.ts` and `DrawingInteraction.ts`.
- Path tests: `test/drawings-path.test.ts`, `test/drawings-interaction.test.ts`, and `test/drawings-painter.test.ts`.
- Price Label implementation: `src/core/model/drawings.ts`, `src/core/drawings/style.ts`, `src/core/drawings/types/PriceLabel.ts`, `src/core/drawings/types/PinnedLabel.ts`, `src/renderers/shared/drawing-geometry.ts`, `src/renderers/native/drawings/DrawingSettingsPopup.ts`, and `src/renderers/native/drawings/DrawingSettingsPanel.ts`.
- Price Label tests: `test/drawings-annotations.test.ts` and `test/drawings-painter.test.ts`.
- Anchored Volume Profile implementation: `src/core/drawings/Drawing.ts`, `src/core/drawings/types/FixedRangeVolumeProfile.ts`, `src/core/drawings/registry.ts`, `src/core/drawings/toolbar.ts`, `src/core/drawings/index.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, and `src/renderers/native/drawings/DrawingSettingsSections.ts`.
- Anchored Volume Profile tests: `test/drawings-avp.test.ts` and Volume toolbar expectations in `test/drawings-frvp.test.ts` and `test/drawings-vwap.test.ts`.
- Brush implementation: `src/core/drawings/types/Freehand.ts` and `src/renderers/native/drawings/DrawingPainter.ts`; capture remains in the shared `DrawingInteraction.ts`.
- Brush tests: `test/drawings-shapes.test.ts` and `test/drawings-painter.test.ts`.
- Horizontal line implementation: `src/core/drawings/types/HorizontalLine.ts`, `src/core/drawings/registry.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`.
- Horizontal line tests: `test/drawings-model.test.ts` and `test/drawings-painter.test.ts`.
- Vertical line implementation: `src/core/drawings/types/VerticalLine.ts`, `src/core/drawings/registry.ts`, `src/core/drawings/geometry.ts`, `src/renderers/native/drawings/Projector.ts`, `src/renderers/native/NativeRenderer.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`.
- Gann Box implementation: `src/core/drawings/types/GannBox.ts`, shared level serialization in `src/core/drawings/types/FibRatios.ts`, factory width in `src/core/drawings/registry.ts`, and secondary edge labels in `src/renderers/native/drawings/DrawingPainter.ts`.
- Vertical line tests: `test/drawings-lines.test.ts`, `test/drawings-interaction.test.ts`, and `test/drawings-painter.test.ts`.
- Text implementation: `src/core/drawings/types/TextLabel.ts` and Escape handling in `src/renderers/native/drawings/UserDrawingController.ts`.
- Text tests: `test/drawings-annotations.test.ts` and `test/drawings-text-inline.test.ts`.
- Gann Box tests: `test/drawings-gann.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-settings-panel.test.ts`.
- Full-suite expectation updates: `test/drawings-controller.test.ts` and `test/drawings-magnifier.test.ts` now include the existing Short Position entry in the Measurements flyout.
- Per-tool notes and status: `docs/tv-reference/price-label/behavior.md`, `docs/tv-reference/long-position/behavior.md`, `docs/tv-reference/short-position/behavior.md`, `docs/tv-reference/gann-box/behavior.md`, `docs/tv-reference/vela-architecture.md`, and `docs/tv-reference/progress.json`.
- Verification: `npm run typecheck`, `npm run i18n:check`, `npm run build`, and CSS lint passed. `npm test -- --maxWorkers=4 --silent` passed 2,850 tests across 244 files. Source ESLint passed.
- The unscoped `npm run lint` command reports two parsing errors from generated `.js` artifacts in `src-tauri/target`; those are build outputs, not source files.
- Long position: `npm run typecheck` passed; `npm run test -- --run test/drawings-measure.test.ts test/drawings-interaction.test.ts` passed 79 tests.
- Short position continuation: typecheck, i18n check, and build passed; the same targeted drawing files passed 81 tests. Vela UI created and selected a Short Position from Measurements; the test was individually removed and Object Tree returned to MAIN CHART, BTCUSDT, Volume.
- Price Label continuation: `npm run typecheck` passed; `npm test -- test/drawings-annotations.test.ts test/drawings-painter.test.ts` passed 34 tests. Vela UI showed sizes 8–40, selected 18 on the test drawing, then returned to MAIN CHART, BTCUSDT, Volume.
- Anchored Volume Profile: AVP + FRVP targeted tests passed (13 tests); the full suite (2,850), typecheck, i18n check, build, CSS lint, and source ESLint passed. Vela UI created the correct tool from its flyout, settings defaults were checked and canceled, then the individual test drawing was deleted; Vela Object Tree returned to baseline.
- Text continuation: the full suite passed (245 files, 2,858 tests); typecheck, build, CSS lint, and targeted source ESLint passed. The unscoped `npm run lint` reports two generated binary JavaScript assets under `src-tauri/target`. Vela and TradingView Object Trees were restored to their respective baselines.
- Gann Box continuation: 56 targeted tests passed across the geometry, painter, and settings-panel files; typecheck, build, and touched-file `git diff --check` passed. Vela smoke confirmed two-click placement, four corner handles, both-edge labels, and the 2 px factory settings after reset. The temporary object was individually removed and Vela returned to `MAIN CHART`, `BTCUSDT`, `Volume`; TradingView returned to the exact four-row baseline.
- TradingView and Vela screenshots were captured during UI checks but were not persisted as files in this repository.

## UNVERIFIED and Known gaps

- Rectangle interaction and settings were not exhaustively observed; see `rectangle/behavior.md` for the exact gaps.
- Trendline remains partial; see `trendline/behavior.md` for its detailed gaps.
- Fib is implemented only for its log-scale option and remains PARTIAL; do not read this report as full TradingView parity.
- Long position remains PARTIAL: Vela UI placement was not visually verified, and settings/menu/drag details remain incomplete.
- Short position remains PARTIAL: only one-click Vela placement/selection was smoke-tested; the near-edge labels/handles crowded the price scale, and the same edge was not tested in TradingView. Remaining toolbar, settings, dragging, modifiers, and timeframe behaviors remain incomplete.
- Path remains PARTIAL: exact endpoint selector options, right-click menu, handle/body interaction, modifiers, magnet, zoom/pan, edge placement, and timeframe visibility remain unverified. DPI/scale was not revalidated for the TradingView continuation capture; Vela's 1435×900 capture also has unknown DPI/scale. Screenshots were not persisted.
- Price Label remains PARTIAL: drag/handle behavior, modifiers, magnet, exact settings ranges, crosshair, right-click, and most toolbar actions remain unverified. Vela's interval/coordinate controls and More menu do not fully match TradingView. Its test was placed at the right plot edge where the tag body clipped; matching TradingView edge behavior remains unverified.
- Anchored Volume Profile remains PARTIAL: Vela uses estimated OHLCV distribution; Ticks Per Row, price-scale labels, Histogram Box styling, exact volume formatting, and UI parity remain incomplete. TradingView modifiers, magnet, preview, cursor/drag states, and pixel measurements remain unverified.
- Brush remains PARTIAL: TradingView body/handle dragging, freeform preview, modifiers, snap, zoom/pan, right-click, and timeframe behavior are unverified. Vela settings and interval visibility remain generic. See `brush/behavior.md`.
- Horizontal line remains PARTIAL: the Vela price tag is inside the plot instead of the price-scale gutter; exact formatting, drag/handle states, modifiers, snap, zoom/pan, edge behavior, timeframe visibility, and many menu/settings controls remain unverified. Current capture DPI/scale was not revalidated; see `horizontal-line/behavior.md`.
- Vertical line remains PARTIAL: the Vela time tag is inside the plot instead of the time-axis gutter, its handle shape and setting label differ, and preview, modifiers, snap, zoom/pan, edge behavior, timeframe visibility, and most menu/settings effects remain unverified. Screenshots were not persisted and current capture DPI/scale was not revalidated; see `vertical-line/behavior.md`.
- Text remains PARTIAL: Vela now uses a 22 px default and the observed fixed size choices; Escape keeps typed Text while Callout Escape remains cancelable. Background, Border, wrap, toolbar actions, handles, dragging, modifiers, snap, zoom/pan, edge placement, timeframe visibility, and pixel dimensions remain unverified. Screenshots were not persisted and capture DPI/scale was not revalidated; see `text/behavior.md`.
- Gann Box remains PARTIAL: TradingView handle/body dragging, hover cursors, modifiers, snap, pan/zoom, edge/future placement, minimum size, and timeframe visibility remain unverified. Background fills, Reverse, Use one color state/effect, exact label sizing, per-level color behavior, and full toolbar/menu parity remain incomplete. Vela handle-axis mapping has model tests but no visual drag test. Current capture DPI/scale was not revalidated and screenshots were not persisted; see `gann-box/behavior.md`.

## Resume point

The 14-item favorite inventory is exhausted. The implementation/reporting pass is complete with documented gaps. The final TradingView Object Tree matches the four-row continuation baseline; the final Vela Object Tree matches `MAIN CHART`, `BTCUSDT`, `Volume`. No additional user decision is required to read this report; further work would mean a separate pass to close the listed UNVERIFIED behavior gaps.
