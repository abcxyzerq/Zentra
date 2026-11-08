# Fixed Range Volume Profile

## Identity and gesture

- Favorite tooltip: **Fixed range volume profile**. No keyboard shortcut appeared.
- Selecting it activated the tool; the chart toolbar displayed `Click to set a point`.
- A two-click gesture placed the fixed range. The test drawing appeared selected after the second point. The exact point-to-point preview and whether the tool stayed active were not recorded.
- The selected drawing showed a volume histogram with two circular handles and a selection range. Exact handle coordinates and the cursor in each hover state were not measured.
- The inspected Inputs fields showed `#1 (bar) = 299` and `#2 (bar) = 277`; these were the test object's coordinates, not defaults.

## Settings and drawing actions

- The Style tab showed Volume profile on, Values off, Width `30%`, Placement `Left`, VAH/VAL/POC on, and Developing POC/Developing VA off. Color swatches were present for up/down volume, value-area up/down, the levels, and Histogram Box. Colors were not changed.
- The Visibility tab showed Ticks, Seconds, Minutes, Hours, Days, Weeks, Months, and Ranges enabled. Displayed bounds were Seconds `1–59`, Minutes `1–59`, Hours `1–24`, Days `1–366`, Weeks `1–52`, and Months `1–12`. No visibility control was changed.
- Settings were canceled. Inputs and Coordinates tab contents beyond the two bar fields, and the full range of controls, remain unverified.
- The selected drawing's More menu contained Visual order, Visibility on intervals, Copy (`Ctrl+C`), and Hide. Visual order contained Bring to front (disabled), Send to back, Bring forward (disabled), and Send backward. Visibility choices were Current interval and above, Current interval and below, Current interval only, and All intervals.
- Copy was not activated to preserve the user's clipboard. Clone was not observed in this menu. Right-click context menu, lock behavior, delete key, double-click, and all other floating-toolbar actions remain unverified.

## Vela comparison

| Behavior | TradingView observation | Vela before this change | Change / gap |
|---|---|---|---|
| Anchors | Two bar coordinates | Two time anchors, horizontal handles | Model shape matches; handle placement and drag parity remain unverified |
| Profile placement | Left | Left | Matches |
| Histogram width | 30% | 35% | Changed the new-drawing default to 30% |
| Levels | VAH, VAL, POC on; developing levels off | Same defaults | Matches |
| Rows and volume source | Row-count default not recorded | 24 rows; estimates from OHLCV | Row count remains unverified; lower-timeframe allocation is a known gap |
| Interval visibility | All time units and ranges enabled; four interval-scope actions in More | Settings show `All timeframes`; no interval submenu in More | Per-interval visibility and timeframe switching remain a gap |
| Layer order and More | Send to back / Send backward enabled; bring-forward options disabled in this state | Duplicate, Bring to front, Send to back, Reset settings | Generic menu actions differ; FRVP-specific parity remains a gap |

Vela's model, compute, canvas painter, hit-test, handles, settings schema, and Volume toolbar registration already existed in `src/core/drawings/types/FixedRangeVolumeProfile.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, `src/renderers/native/drawings/DrawingSettingsSections.ts`, and `src/core/drawings/registry.ts`. The smallest observed mismatch was the default width; the shared defaults now use 30%. Existing `AnchoredVolumeProfile` overrides its width and placement, so this change preserves its 30% / Right defaults.

The Vela browser smoke confirmed the settings panel shows Rows `24`, Value Area `70`, Width `30`, Anchor `Left`, profile on, Values off, VAH/VAL/POC on, and developing levels off. Its floating toolbar has Settings, Lock, Delete, and More; More contains Duplicate, Bring to front, Send to back, and Reset settings. The settings panel's visibility control is `Show on All timeframes`. A two-click smoke placed both anchors at the same chart point because the browser control exposed center-clicks only; the degenerate test object was removed individually, and Vela's Object Tree returned to Main chart and Volume. This does not verify non-degenerate rendering or dragging.

## Model, verification, and cleanup

- Suggested model: two time anchors bounding an inclusive bar range; derive the price rows from the selected bars, then persist histogram and level style in drawing props. Vela already follows this model with its `{time, price}` anchor records and horizontal-only anchor freedom.
- `test/drawings-frvp.test.ts` checks the two-anchor tool, default style, anchor placement, width geometry, live range recomputation, and serialization.
- TradingView's one test object was removed individually with its own floating-toolbar Remove action. The Object Tree returned to the verified four-row baseline: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`. Existing chart annotations were left untouched.

## UNVERIFIED and Known gaps

- Rubber-band preview, Escape, directional edge cases, future-space placement, Shift/Ctrl/Alt, magnet/snap, pan/zoom anchoring, hover cursors, body and handle dragging, exact handle size, delete key, double-click, and timeframe switching were not observed.
- The complete Inputs/Coordinates controls, right-click menu, Clone/Copy, lock, and every floating-toolbar action were not tested. Copy remains intentionally untested to avoid replacing clipboard contents.
- Lower-timeframe volume distribution, exact TradingView row-count default, non-degenerate histogram rendering, drag behavior, and per-interval visibility remain unverified in Vela.
- TradingView screenshot bytes could not be persisted. The latest capture was 1179×809; the earlier host calibration was 192 DPI / 200% but was not revalidated, so no logical-pixel measurements are claimed.
