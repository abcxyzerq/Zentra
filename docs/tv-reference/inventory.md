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
| 6 | Path | Not shown | `path` | `src/core/drawings/types/Path.ts` | TODO |
| 7 | Price label | Not shown | `pricelabel` | `src/core/drawings/types/PriceLabel.ts` | TODO |
| 8 | Anchored volume profile | Not shown | No dedicated equivalent found | — | TODO |
| 9 | Fixed range volume profile | Not shown | `fixedrangevp` | `src/core/drawings/types/FixedRangeVolumeProfile.ts` | TODO |
| 10 | Brush | Not shown | `freehand` | `src/core/drawings/types/Freehand.ts` | TODO |
| 11 | Horizontal line | Not shown | `hline` | `src/core/drawings/types/HorizontalLine.ts` | TODO |
| 12 | Vertical line | Not shown | `vline` | `src/core/drawings/types/VerticalLine.ts` | TODO |
| 13 | Text | Not shown | `text` | `src/core/drawings/types/TextLabel.ts` | TODO |
| 14 | Gann box | Not shown | `gannbox` | `src/core/drawings/types/GannBox.ts` | TODO |

## Safety notes

- Do not use bulk drawing deletion or alter favorites.
- Treat all pre-existing chart marks as user data, even if the Object Tree lists only Rectangle.
- Trading and account controls remain untouched.

## Continuation baseline

After the user cleared the TradingView Object Tree, the fresh baseline was four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy` (zero drawing rows). Long and Short position test drawings were individually removed. A second Short test was reversed to Long, then removed through its own toolbar; the four-row baseline was rechecked. Existing chart marks remained untouched.
