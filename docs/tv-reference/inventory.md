# TradingView favorite drawing tools

## Baseline before drawing tests

- Captured in TradingView Desktop 3.5.0.8375, chart BLACKBULL:NAS100, 5-minute interval.
- Object Tree rows: NAS100 · BlackBull Markets, 5; AA-VP; SMT³; indexlibraryy; Rectangle.
- Baseline count: 5 visible object rows total (chart + 3 indicators + 1 drawing); 1 drawing object (Rectangle).
- Scrolling the Object Tree did not reveal additional rows.
- The chart also shows many lines, shaded boxes, and labels. Their ownership is unverified; treat all as user content and do not alter them.
- Display capture: 1440×900 px; TradingView window DPI: 192 (200% scale). Convert capture pixels to logical pixels by 0.5 when recording measurements.
- Tooltips were read after selecting each favorite and leaving the pointer over it for about 1.1 s. No shortcut was shown in these tooltips.
- A Trendline test object was added, inspected, and individually removed. The Object Tree returned to the five-row baseline.
- Screenshots were captured through Computer Use after UI actions, but the returned image bytes could not be written into this repository in this session.

## Verified inventory, left to right

| # | Tooltip name | Shortcut shown | Current Vela tool | Vela file | Status |
|---:|---|---|---|---|---|
| 1 | Trendline | Not shown | `trendline` | `src/core/drawings/types/TrendLine.ts` | PARTIAL |
| 2 | Rectangle | Not shown | `box` | `src/core/drawings/types/Box.ts` | PARTIAL |
| 3 | Fib retracement | Not shown | `fibretracement` | `src/core/drawings/types/FibRetracement.ts` | PARTIAL |
| 4 | Long position | Not shown | `position` | `src/core/drawings/types/PositionTool.ts` | PARTIAL |
| 5 | Short position | Not shown | `shortposition` | `src/core/drawings/types/PositionTool.ts` | PARTIAL |
| 6 | Path | Not shown | `path` | `src/core/drawings/types/Path.ts` | PARTIAL |
| 7 | Price label | Not shown | `pricelabel` | `src/core/drawings/types/PriceLabel.ts` | PARTIAL |
| 8 | Anchored volume profile | Not shown | `anchoredvolumeprofile` | `src/core/drawings/types/FixedRangeVolumeProfile.ts` | PARTIAL |
| 9 | Fixed range volume profile | Not shown | `fixedrangevp` | `src/core/drawings/types/FixedRangeVolumeProfile.ts` | PARTIAL |
| 10 | Brush | Not shown | `freehand` | `src/core/drawings/types/Freehand.ts` | PARTIAL |
| 11 | Horizontal line | Not shown | `hline` | `src/core/drawings/types/HorizontalLine.ts` | PARTIAL |
| 12 | Vertical line | Not shown | `vline` | `src/core/drawings/types/VerticalLine.ts` | PARTIAL |
| 13 | Text | Not shown | `text` | `src/core/drawings/types/TextLabel.ts` | PARTIAL |
| 14 | Gann box | Not shown | `gannbox` | `src/core/drawings/types/GannBox.ts` | PARTIAL |

## Safety notes

- Do not use bulk drawing deletion or alter favorites.
- Treat all pre-existing chart marks as user data, even if the Object Tree lists only Rectangle.
- Trading and account controls remain untouched.

## Continuation baseline

After the user cleared the TradingView Object Tree, the fresh baseline was four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy` (zero drawing rows). Long and Short position test drawings were individually removed. A second Short test was reversed to Long, then removed through its own toolbar; the four-row baseline was rechecked. Existing chart marks remained untouched.

Path was then drawn as a three-vertex path, its Style and Visibility settings were opened and canceled, and the test drawing was removed individually. The Object Tree returned to the same four rows. The Path tooltip showed no shortcut. The current CUA capture displayed at 1180×810 image pixels; DPI/scale was not revalidated for this capture, so no logical-pixel conversion is claimed.

The Vela debug app also completed a Path smoke test: the Shapes flyout showed Path checked, a multi-vertex Path was placed and selected, the floating toolbar showed 2 px, and the terminal arrow rendered. The test Path and one earlier mis-targeted temporary Rotated Rectangle were individually deleted. Vela's Object Tree returned to `MAIN CHART`, `BTCUSDT`, and `Volume`. The Vela CUA capture was 1435×900; its DPI/scale is unknown and no measurements were taken.

Price Label was observed with one price/bar point, the font-size options 8–40, coordinate and interval visibility controls, a lock toggle, and More actions. Its test drawing was removed individually. TradingView returned to the exact four-row baseline; Vela returned to `MAIN CHART`, `BTCUSDT`, and `Volume` after its one-click smoke test and 18 px selection.

Fixed Range Volume Profile was verified as a two-click tool with no shortcut shown. Its settings showed Width 30%, Placement Left, profile on, values off, VAH/VAL/POC on, and developing levels off. More exposed Visual order, Visibility on intervals, Copy (`Ctrl+C`), and Hide; interval choices were Current interval and above, Current interval and below, Current interval only, and All intervals. The test object was removed through its own floating toolbar; the Tree returned to the four-row continuation baseline. The latest capture was 1179×809; the prior 192 DPI / 200% calibration was not rechecked, so no pixel measurements are claimed.

Brush was observed next. It remained armed after a press-drag-release stroke and Escape exited the tool. The selected stroke showed two endpoint handles; width was 2 px with choices 1–4 px. Its More menu included visual order, interval visibility, Clone (`Ctrl`+drag), Copy (`Ctrl+C`), and Hide. Two test strokes were individually removed, restoring the exact four-row continuation baseline. Capture was 1180×810; DPI/scale was not revalidated. See `brush/behavior.md` for limitations.

Horizontal line was observed next. One click placed a line with one price anchor; selected-line deletion restored the four-row continuation baseline. The Style dialog showed Price label enabled and the line style offered four widths plus Solid/Dashed/Dotted. Vela was updated to a 1 px solid default with a persisted Show price option; the UI smoke test was individually deleted. See `horizontal-line/behavior.md`. Current capture DPI/scale was not revalidated.

Vertical line was observed next. One click placed a full-height line anchored to time; its single square handle was at the bottom, and the time label appeared on the bottom axis. Vela's default is now 1 px solid with a persisted time-label toggle and a bottom-positioned handle. The TradingView and Vela test lines were individually removed; the TradingView four-row baseline and Vela three-row baseline were rechecked. Current capture DPI/scale was not revalidated, and screenshots were not persisted. See `vertical-line/behavior.md`.

Text was observed next. One click opened an inline editor at the anchor; Escape ended editing and kept the typed text, and a second Escape deselected it. Settings exposed a 22 px default and a fixed size list; the test was individually removed and the four-row TradingView baseline was rechecked. Vela's Text Escape path was smoke-tested and its test object individually removed, restoring `MAIN CHART`, `BTCUSDT`, and `Volume`. Capture DPI/scale was not revalidated and screenshots were not persisted. See `text/behavior.md`.

Gann Box was observed last. Two clicks completed the box; default price levels were 0, .25, .5, .75, and 1, while only time levels 0 and 1 were enabled. Labels were on at left/right/top/bottom, Angles and both backgrounds were off, and the selected object showed four corner handles. Visibility groups were enabled, and the toolbar width default was 2 px. Vela now models independent time-level states, edge labels, optional diagonals, and four handles. Its temporary object was reset to factory width and individually removed; the Vela Object Tree returned to `MAIN CHART`, `BTCUSDT`, `Volume`. Details and gaps are in `gann-box/behavior.md`.
