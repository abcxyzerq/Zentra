# Anchored volume profile

## Identity and gesture

- TradingView tooltip: **Anchored volume profile**. The tooltip showed no keyboard shortcut.
- Selecting the favorite activated the drawing tool and showed `Click to set a point`.
- One click created one selected drawing. Coordinates had one `#1 (bar)` field and no price coordinate. Dragging its handle changed only the bar index (observed from 299 to 274).
- The profile data starts at the anchored bar and continues to the latest available bar. The histogram's default Placement was Right; width was 30% of the box.
- Escape, rubber-band preview, Shift/Ctrl/Alt, magnet state, hover cursors, body drag, and handle geometry were not recorded.

## TradingView states and actions

- Settings tabs observed: Inputs, Style, Coordinates, Visibility. Dialogs were canceled.
- Inputs defaults/options: Rows Layout `Number Of Rows` (`Number Of Rows` / `Ticks Per Row`); Row Size `400`; Volume `Up/Down` (`Up/Down` / `Total` / `Delta`); Value Area Volume `70`.
- Style defaults: Volume profile on; Values off; Width (% of the box) `30`; Placement `Right`; VAH, VAL, and POC on; Developing POC and Developing VA off; Labels on price scale on. Up/Down and value-area colors plus Histogram Box color were present; user-customized colors were not copied.
- Coordinates contained only `#1 (bar)`. Visibility showed Ticks, Seconds, Minutes, Hours, Days, Weeks, and Months enabled; Ranges disabled. The profile remained visible after switching from 5m to 15m and back to 5m.
- More menu exposed Visual order, Visibility on intervals, Copy (`Ctrl+C`), and Hide. Right-click additionally exposed Template, Object tree, Lock, Remove (`Del`), and Settings. Lock and Hide were toggled back to their original states. The test profile was individually deleted.
- After cleanup, Object Tree matched the fresh four-row baseline: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy`. No other drawing was touched.

## Vela implementation and comparison

- Before this change, Vela had no Anchored Volume Profile. It had a two-anchor `FixedRangeVolumeProfile` and an unrelated one-anchor `AnchoredVwap`.
- Vela now registers `anchoredvolumeprofile` under the Volume flyout. One click creates a single time anchor; bars are queried from that time through the latest available bar; the right side of the range hosts the histogram. Defaults match the observed 400 rows, 30% width, Right placement, Up/Down layout, and 70% value area. The model has one horizontal handle and reuses native Canvas painting, selection, serialization, and generic Coordinates/Visibility settings.
- Vela's profile estimates volume from OHLCV bars; it does not reproduce TradingView's lower-timeframe volume allocation. `Ticks Per Row` is not implemented. Price-scale labels and the Histogram Box style are not implemented. Value labels use rounded integer volume. Exact row layout, handle pixels, crosshair, drag preview, modifier, menu, and edge behavior remain unverified in Vela.
- Vela's UI verification placed one AVP from the Volume flyout. Its settings displayed Row Size 400, Value Area Volume 70, Width 30%, Volume profile enabled, Values disabled, Volume Up/Down, and Placement Right. Settings were closed with Cancel. Its Show on control is a simplified `All timeframes` option rather than TradingView's per-unit visibility controls. An AX-targeted flyout click initially activated Anchored VWAP; selecting the visible AVP row by screen coordinates activated and placed Anchored Volume Profile correctly, so no source change was needed for that mismatch.

## Model and verification

- Suggested model: one time anchor; ignore anchor price; compute profile over `[anchor.time, latestBar.time]`; persist profile style in drawing props. Vela uses the existing `{time, price}` anchor record and frees only its time axis.
- Vela geometry tests cover one-click anchor schema, end-of-data range, right placement, width, single handle, toolbar registration, defaults, and settings serialization.
- `npm run typecheck`, `npm run i18n:check`, `npm run lint:css`, targeted source ESLint, and `npm run build` passed. The full suite passed (244 files, 2,850 tests); AVP + FRVP targeted tests passed (13 tests).

## UNVERIFIED and Known gaps

- TradingView keyboard modifiers, magnet/snap, preview/Escape, hover/cursor states, selected handle size, body/handle drag variants, zoom/pan behavior, and exact pixel measurements were not observed. TradingView screenshot bytes were not persisted.
- Current continuation capture displayed at 1180×810. The earlier host calibration was 192 DPI / 200% scaling, but it was not revalidated for this capture; no logical-pixel measurements are claimed.
- Vela UI smoke confirmed placement, the settings defaults above, and deletion of only the test drawing; Object Tree returned to `MAIN CHART`, `BTCUSDT`, `Volume`. Tick Per Row, lower-timeframe accuracy, price-scale labels, Histogram Box styling, exact volume formatting, menu/settings effect parity, and drawing interaction parity remain open.
- The Vela capture was 1436×907; DPI/scale was not validated, so no logical-pixel measurements are claimed. TradingView screenshot bytes were not persisted.
