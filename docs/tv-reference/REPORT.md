# TradingView Drawing Reference Report

Status: **IN PROGRESS — tools 1–4 are PARTIAL; continuing with tool 5 (Short position)**.

## Object Tree

The original recorded baseline contained five rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`, and one `Rectangle`.

The earlier inspection showed six rows, including two `Rectangle` rows, so work stopped before starting Fib retracement. After the user cleared the Object Tree, TradingView was raised and the current list was verified as four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. This is the fresh baseline for continuing.

**Original baseline restored: No. Fresh four-row resume baseline verified after Long position cleanup: Yes.** Other annotations remain visible on the chart and were not touched. The Vela chart showed its baseline (`MAIN CHART`, `BTCUSDT`, `Volume`); no Long position test object was created there because its Measurements flyout did not open.

## Tool status

| # | Tool | Status | Commit / implementation | Tests and gaps |
| --- | --- | --- | --- | --- |
| 1 | Trendline | PARTIAL | `efd67a7` — `feat(drawing): trendline match TradingView behavior` | Trendline extension test added. Stats, middle point, price labels, context menu, interval visibility, snapping, modifiers, zoom/pan, and several edge cases remain incomplete or unverified. |
| 2 | Rectangle | PARTIAL | `2c86624` — `feat(drawing): rectangle match TradingView behavior` | Added drag placement, dashed midpoint, left/right extensions, and geometry/interaction tests. Targeted drawing tests passed; full suite passed with four workers (2,837 tests). Handle/body dragging, context menu, modifier/snap behavior, interval visibility, and full toolbar/settings parity remain unverified. |
| 3 | Fib retracement | PARTIAL | `feat(drawing): fib retracement match TradingView behavior` | Targeted tests pass. Interaction, toolbar, menu, visibility, and rendered Vela log-scale parity remain incomplete; see `fib-retracement/behavior.md`. |
| 4 | Long position | PARTIAL | `feat(drawing): long position match TradingView behavior` | One-click placement, default geometry, risk/account defaults, and four handles updated with targeted tests. Vela visual smoke test and several TradingView interactions remain unverified; see `long-position/behavior.md`. |
| 5–14 | Short position, Path, Price label, Anchored volume profile, Fixed range volume profile, Brush, Horizontal line, Vertical line, Text, Gann box | TODO | Not started | No observations or Vela changes made. |

## Files and verification

- Rectangle implementation: `src/core/drawings/registry.ts`, `src/core/drawings/types/Box.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, and English message catalog files.
- Rectangle tests: `test/drawings-box-handles.test.ts`, `test/drawings-interaction.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-model.test.ts`.
- Fib retracement implementation: `src/core/drawings/types/FibRetracement.ts`, `src/renderers/native/drawings/DrawingSettingsPanel.ts`, and locale catalogs.
- Fib tests: `test/drawings-fib.test.ts` and `test/drawings-settings-panel.test.ts`.
- Long position implementation: `src/core/drawings/types/PositionTool.ts`.
- Long position tests: `test/drawings-interaction.test.ts` and `test/drawings-measure.test.ts`.
- Per-tool notes and status: `docs/tv-reference/long-position/behavior.md`, `docs/tv-reference/vela-architecture.md`, and `docs/tv-reference/progress.json`.
- Verification: `npm run typecheck`, `npm run i18n:check`, `npm run build`, and CSS lint passed. `npm run test -- --maxWorkers=4` passed 2,837 tests. Source ESLint passed.
- The unscoped `npm run lint` command reports two parsing errors from generated `.js` artifacts in `src-tauri/target`; those are build outputs, not source files.
- Long position: `npm run typecheck` passed; `npm run test -- --run test/drawings-measure.test.ts test/drawings-interaction.test.ts` passed 79 tests.
- TradingView and Vela screenshots were captured during UI checks but were not persisted as files in this repository.

## UNVERIFIED and Known gaps

- Rectangle interaction and settings were not exhaustively observed; see `rectangle/behavior.md` for the exact gaps.
- Trendline remains partial; see `trendline/behavior.md` for its detailed gaps.
- Fib is implemented only for its log-scale option and remains PARTIAL; do not read this report as full TradingView parity.
- Long position remains PARTIAL: Vela UI placement was not visually verified, and settings/menu/drag details remain incomplete.
- Tools 5–14 have not been inspected or implemented yet.

## Resume point

Continue with Short position using the verified four-row TradingView baseline. Leave all visible pre-existing chart annotations untouched, and compare the Object Tree with this baseline after each test.
