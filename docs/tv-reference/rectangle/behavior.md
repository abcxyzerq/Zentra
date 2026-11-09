# Rectangle — TradingView behavior notes

Status: **PARTIAL**. GUI observations are from TradingView Desktop 3.5.0.8375 on `BLACKBULL:NAS100`, 5m. Capture: 1440×900 px, display DPI 192, Windows scale 200% (1 screenshot px ≈ 0.5 logical px). Screenshots were not saved in this repository.

## Identity and placement

- Tooltip name: **Rectangle**. The tooltip did not show a shortcut.
- Two opposite-corner anchors. Both gestures place the rectangle: click, move, click (no button held), or press → drag → release. The chart previews a rubber-band rectangle from the first corner to the cursor. The tool stays active after placement.
- The selected rectangle showed a center dashed line and a fill. The initial tool state, Escape behavior, placement in future space, all four drawing directions, and minimum-size behavior were not fully verified.
- A sampled selected rectangle was about 70×50 capture px, or 35×25 logical px at the recorded scale. This is one observation, not a minimum size.

## Selection and geometry

- Eight circular handles: four corners and four side midpoints. Observed handle diameter was about 12 capture px (about 6 logical px at 200% scale).
- Dashed horizontal and vertical crosshair guides appeared at the pointer. The rectangle remained behind its selected handles and floating toolbar; layer-order choices were not activated.
- Two stored anchors are opposite corners. TradingView’s Coordinates tab showed #1 price 27379.97 / bar 303 and #2 price 27358.44 / bar 307. Recommend storing anchors as time + price, with pixel coordinates derived from the current scales.
- Dragging each handle, dragging the body, crossing the opposite edge, zoom/pan, timeframe changes, Delete, double-click, and right-click were not exhaustively tested.

## Floating toolbar and menus

Accessibility exposed these controls in order: Templates; line color; fill/background color; text color; line width (shown as 2 px); style; settings; remove; More. Exact hover tooltip text and every submenu action were not verified.

The More menu exposed Visual order, Visibility on intervals, Clone (Ctrl+drag), Copy (Ctrl+C), and Hide. The interval submenu included current interval, above/below, only, and all intervals. No clone, copy, layer-order, or visibility option was activated.

## Settings observed

Every settings dialog was closed with **Cancel**.

| Tab | Observed values and controls |
| --- | --- |
| Style | Extend defaulted to “Don’t extend”; options included extending left/right. “Middle line” and “Background” were checked. Border color and template controls were present. The effect of extension was not tested. |
| Text | Empty text (“Add text”), size 14, bold/italic controls, vertical Bottom, horizontal Right, and text color. |
| Coordinates | #1: 27379.97, bar 303. #2: 27358.44, bar 307. |
| Visibility | Ticks, Seconds, Minutes, Hours, Days, Weeks, Months, and Ranges were checked. Ranges shown: seconds 1–59, minutes 1–59, hours 1–24, days 1–366, weeks 1–52, months 1–12. |

## Vela comparison

| Behavior | TradingView | Vela before this change | Difference / action |
| --- | --- | --- | --- |
| Placement | Click-move-click or press-drag-release; active tool remains armed | Box inherited click-per-anchor; a drag left a draft until a second click | Box selects `drag` placement, which accepts both gestures: a press that travels past the slop finishes on release, a plain click keeps the draft armed until the next click. Interaction tests cover both gestures, with and without the magnet. |
| Anchors and handles | Two corners; eight circular handles | Two time/price anchors; eight handles already existed | Geometry model reused; handle size/drag parity remains unverified. |
| Middle line | Enabled by default; dashed in the observed drawing | Absent | Added a persisted `midline` setting and dashed painter segment. |
| Line width | Floating toolbar showed 2 px | Registry default was 1 px | Box default changed to 2 px. |
| Extend | Left/right extension choices in Style | Absent | Added left/right extension stored in the shared style fields, so Style shows the same Extend selector as the line tools, with viewport bounds. Render effect is inferred; TradingView’s extension effect was not toggled. |
| Settings, menus, and visibility | Four settings tabs and drawing menu described above | Partial generic drawing settings/actions | Exact floating-toolbar, settings, context-menu, and interval-visibility parity remains open. |

Vela app smoke test after the placement fix: one drag created the selected rectangle and released it with a dashed midpoint, eight round handles, and the floating toolbar visible. Deleting that test object restored Object Tree to its baseline rows (`MAIN CHART`, `BTCUSDT`, `Volume`); the Object Tree panel was closed afterward.

## UNVERIFIED and Known gaps

- No saved screenshot artifacts; the notes are based on live UI observation only.
- TradingView handle/body dragging, cursor changes on hover, right-click menu contents, Delete/double-click behavior, Shift/Ctrl/Alt effects, magnet state, chart-edge/future placement, pan/zoom anchoring, and timeframe visibility remain unverified.
- Exact tool-button tooltip strings, each floating-toolbar submenu, layer ordering, clone/copy, and every coordinate/visibility control range were not exhaustively explored.
- The extend-left/right drawing effect in Vela is inferred from the labels and chart-edge wording; it was not confirmed by toggling the TradingView setting.
- No screenshot files were persisted; Vela's placement and cleanup were checked in the live app.
