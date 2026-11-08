1. Trendline: current drawing = trendline (src/core/drawings/types/TrendLine.ts)
2. Rectangle: current drawing = box (src/core/drawings/types/Box.ts)
3. Fib retracement: current drawing = fibretracement (src/core/drawings/types/FibRetracement.ts)
4. Long position: current drawing = position (src/core/drawings/types/PositionTool.ts)
5. Short position: current drawing = position (src/core/drawings/types/PositionTool.ts)
6. Path: current drawing = path (src/core/drawings/types/Path.ts)
7. Price label: current drawing = pricelabel (src/core/drawings/types/PriceLabel.ts)
8. Anchored volume profile: no direct type found in the initial source scan. AnchoredVwap is distinct.
9. Fixed range volume profile: current drawing = fixedrangevp (src/core/drawings/types/FixedRangeVolumeProfile.ts)
10. Brush: current drawing = freehand (src/core/drawings/types/Freehand.ts)
11. Horizontal line: current drawing = hline (src/core/drawings/types/HorizontalLine.ts)
12. Vertical line: current drawing = vline (src/core/drawings/types/VerticalLine.ts)
13. Text: current drawing = text (src/core/drawings/types/TextLabel.ts)
14. Gann box: current drawing = gannbox (src/core/drawings/types/GannBox.ts)

The table mapping is based on type IDs and registry constructors in src/core/drawings/registry.ts. Confirm runtime tool wiring before declaring a match.
