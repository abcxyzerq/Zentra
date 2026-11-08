# Path — TradingView behavior notes

Status: **PARTIAL**. Observed in TradingView Desktop 3.5.0.8375 on BLACKBULL:NAS100, 5m. The fresh Object Tree baseline was four rows: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, and `indexlibraryy`.

## Identity and placement

- Favorite tooltip: **Path**. No shortcut was shown.
- Selected from the favorites bar; the Path tool was highlighted in the drawing toolbar.
- Three chart clicks placed three vertices; a double-click at the last vertex completed the path. It stayed selected, and the placement tool ended.
- The line connected the vertices and showed an arrow at its last segment. The middle vertex was behind the floating toolbar in the capture, so the visible handle count was not measured independently.
- Default floating-toolbar width read **2 px**. Color is user-customized and excluded from matching.
- The chart viewport capture displayed at 1180×810 image pixels. DPI/scale was not revalidated in this continuation, so pixel measurements are not converted to logical pixels.

## Selection, toolbar, settings, and menus

- The selected path appeared as one Object Tree row and showed a floating toolbar. Its controls were Templates, line color, width, line style, settings, lock, remove, and More.
- More listed Visual order, Visibility on intervals, Clone (Ctrl+Drag), Copy (Ctrl+C), and Hide. Visual order exposed Bring to front, Send to back, Bring forward, and Send backward. No ordering action was applied.
- Settings tabs observed: **Style** and **Visibility**. Style showed line color, line style, and separate start/end marker selectors. The selectors' option menus were not opened.
- Visibility showed checked Ticks, Seconds (1–59), Minutes (1–59), Hours (1–24), Days (1–366), Weeks (1–52), Months (1–12), and Ranges. No visibility setting was changed.
- Every Path settings dialog was closed with **Cancel**. No template or default was saved.
- Right-click menu, marker selector options, and effect of each toolbar/menu action remain unverified.

## Vela comparison and implementation

| Behavior | TradingView | Vela before change | Change / remaining gap |
| --- | --- | --- | --- |
| Placement | Variable click-per-vertex; double-click finishes; three-click test remained selected | Shared `PathDrawing` supported click-per-vertex and double-click finish | Added Path-specific interaction regression test; existing placement state machine retained. |
| Geometry | Open connected segments with a terminal arrow | `PathDrawing` already projected time/price anchors and hit-tested each segment; painter always drew end arrow | Kept time/price geometry; added configurable start/end heads and preserved the default terminal arrow. |
| Selection | Vertices are individually editable; selected row and toolbar appeared | Shared segment handle points map one-for-one to anchors | Added geometry/handle/hit-test test. The exact TradingView handle count and drag behavior remain unverified. |
| Settings | Line color/style, endpoint selectors, and interval visibility | Generic line/text and visibility controls; no Path endpoint settings | Added start/end arrow settings using the shared drawing schema. Exact selector menu options and presentation remain unverified. |
| Width | Floating toolbar showed 2 px | Registry default was 2 px | Same default retained. |

Vela touchpoints: `src/core/drawings/types/Path.ts`, `PathDrawing.ts`, `src/core/drawings/registry.ts`, `src/renderers/native/drawings/DrawingPainter.ts`, and `DrawingInteraction.ts`. Targeted tests were added for geometry, arrow endpoints, settings persistence, and multi-vertex placement.

### Vela UI smoke

- Confirmed **Path** was checked in the Shapes flyout, placed three vertices, then double-clicked a fourth endpoint. Vela created a selected `Path` row with the floating drawing toolbar and its `2 px` width control; the terminal arrow was visible.
- Deleted only that selected Path with **Delete**. The Object Tree returned to exactly `MAIN CHART`, `BTCUSDT`, and `Volume`.
- During an earlier mis-targeted menu selection, a temporary Rotated Rectangle was created and individually deleted before this Path run; no test objects remain.
- The CUA image was 1435×900. DPI/scale was not available for this Vela capture, and no logical-pixel measurements were taken. The screenshots were displayed but not persisted in the repository.

## Cleanup and evidence

- The TradingView test drawing was removed through its individual Object Tree Remove control. The TradingView Object Tree returned to exactly the fresh four-row baseline. All pre-existing visible chart annotations and indicators were left untouched.
- The Vela test Path and the temporary Rotated Rectangle were removed individually. Vela returned to its three-row baseline (`MAIN CHART`, `BTCUSDT`, `Volume`).
- The Path settings dialogs were canceled. Favorite configuration, saved templates, account, chart settings, trades, and alerts were not changed.
- Computer Use screenshots were displayed after actions but could not be persisted under `docs/tv-reference/path/`.

## UNVERIFIED and Known gaps

- Start/end selector options, right-click menu, hover cursors, rubber-band preview, exact handle dimensions, and individual handle/body drag behavior.
- Shift/Ctrl/Alt modifiers, magnet snapping, Escape during Path placement, zoom/pan anchoring, future-space/edge behavior, and timeframe visibility changes.
- Full floating-toolbar submenu behavior and Vela UI visual parity remain incomplete; the Vela smoke only confirmed Path selection, placement, width control, and cleanup.
- DPI/scale conversion is unknown for this continuation capture; measurements are intentionally omitted.
