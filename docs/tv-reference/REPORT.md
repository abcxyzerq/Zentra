# TradingView Drawing Reference Report

Status: **IN PROGRESS — tool 3 (Fib retracement) is PARTIAL; continuing with tool 4**.

## Object Tree

The original recorded baseline contained five rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`, and one `Rectangle`.

The earlier inspection showed six rows, including two `Rectangle` rows, so work stopped before starting Fib retracement. After the user cleared the Object Tree, TradingView was raised and the current list was verified as four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. This is the fresh baseline for continuing.

**Original baseline restored: No. Resume baseline verified after Fib cleanup: Yes, four rows.** Other annotations remain visible on the chart and were not touched. The Vela smoke-test chart also returned to its baseline (`MAIN CHART`, `BTCUSDT`, `Volume`) after the test Fib was individually removed.

## Tool status

| # | Tool | Status | Commit / implementation | Tests and gaps |
| --- | --- | --- | --- | --- |
| 1 | Trendline | PARTIAL | `efd67a7` — `feat(drawing): trendline match TradingView behavior` | Trendline extension test added. Stats, middle point, price labels, context menu, interval visibility, snapping, modifiers, zoom/pan, and several edge cases remain incomplete or unverified. |
| 2 | Rectangle | PARTIAL | `2c86624` — `feat(drawing): rectangle match TradingView behavior` | Added drag placement, dashed midpoint, left/right extensions, and geometry/interaction tests. Targeted drawing tests passed; full suite passed with four workers (2,837 tests). Handle/body dragging, context menu, modifier/snap behavior, interval visibility, and full toolbar/settings parity remain unverified. |
| 3 | Fib retracement | PARTIAL | `feat(drawing): fib retracement match TradingView behavior` | Targeted tests pass. Interaction, toolbar, menu, visibility, and rendered Vela log-scale parity remain incomplete; see `fib-retracement/behavior.md`. |
| 4–14 | Long position, Short position, Path, Price label, Anchored volume profile, Fixed range volume profile, Brush, Horizontal line, Vertical line, Text, Gann box | TODO | Not started | No observations or Vela changes made. |

## Files and verification

- Rectangle implementation: `src/core/drawings/registry.ts`, `src/core/drawings/types/Box.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, and English message catalog files.
- Rectangle tests: `test/drawings-box-handles.test.ts`, `test/drawings-interaction.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-model.test.ts`.
- Fib retracement implementation: `src/core/drawings/types/FibRetracement.ts`, `src/renderers/native/drawings/DrawingSettingsPanel.ts`, and locale catalogs.
- Fib tests: `test/drawings-fib.test.ts` and `test/drawings-settings-panel.test.ts`.
- Rectangle notes and status: `docs/tv-reference/rectangle/behavior.md`, `docs/tv-reference/vela-architecture.md`, and `docs/tv-reference/progress.json`.
- Verification: `npm run typecheck`, `npm run i18n:check`, `npm run build`, and CSS lint passed. `npm run test -- --maxWorkers=4` passed 2,837 tests. Source ESLint passed.
- The unscoped `npm run lint` command reports two parsing errors from generated `.js` artifacts in `src-tauri/target`; those are build outputs, not source files.
- TradingView and Vela screenshots were captured during UI checks but were not persisted as files in this repository.

## UNVERIFIED and Known gaps

- Rectangle interaction and settings were not exhaustively observed; see `rectangle/behavior.md` for the exact gaps.
- Trendline remains partial; see `trendline/behavior.md` for its detailed gaps.
- Fib is implemented only for its log-scale option and remains PARTIAL; do not read this report as full TradingView parity.
- Tools 4–14 have not been inspected or implemented yet.

## Resume point

Continue with Long position using the verified four-row TradingView baseline. Leave all visible pre-existing chart annotations untouched, and compare the Object Tree with this baseline after each test.
