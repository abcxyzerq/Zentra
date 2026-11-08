# Brush

## Reference and identity

- TradingView Desktop 3.5.0.8375, `BLACKBULL:NAS100`, 5-minute interval.
- Favorite tool #10 was verified by tooltip as **Brush**. No keyboard shortcut appeared.
- Clicking it also highlighted the Brush tool in the left drawing toolbar.
- Current continuation baseline before this inspection: `NAS100 · BlackBull Markets, 5`, `AA-VP`, `SMT³`, `indexlibraryy` (four rows, zero drawing rows).

## TradingView behavior observed

| Area | Observation |
| --- | --- |
| Placement | One press-drag-release gesture created one Brush object. A bare click was not tested. The line drawn was straight because the available gesture could only drag between two points. |
| Completion | Brush stayed armed after drawing. Pressing Escape after the gesture exited the active tool. Escape during a gesture was not tested. |
| Preview | A curved/freehand rubber-band preview was not captured. |
| Selection | The selected test stroke showed two small blue-ring handles at its endpoints. Exact pixel dimensions and handle drag behavior were not measured. |
| Stroke | The selected test stroke appeared as one thin, solid line. The selected toolbar showed 2 px. |
| Color and width | The color palette showed opacity at 100%; it was canceled without a change. Width options were 1, 2, 3, and 4 px, with 2 px selected. |
| Settings | Style showed a line color swatch and preview, start/end style controls whose exact names were not established, and an unchecked Background control with its color swatch disabled. Settings were canceled. |
| Visibility | Ticks, Seconds (1–59), Minutes (1–59), Hours (1–24), Days (1–366), Weeks (1–52), Months (1–12), and Ranges were enabled. The dialog was canceled. |
| More menu | Visual order; Visibility on intervals; Clone (`Ctrl`+drag); Copy (`Ctrl+C`); Hide. Visual order exposed Bring to front, Send to back, Bring forward, and Send backward. Interval visibility exposed Current interval and above, Current interval and below, Current interval only, and All intervals. Clone and Copy were not activated. |
| Magnet and modifiers | Not verified. |
| Hover, cursor, crosshair, body drag, handle drag, right-click menu | Not verified. |
| Zoom, pan, future area, chart edge, timeframe visibility | Not verified. |

The dialog and menus were inspected without applying a setting. No default or template was saved. No Trade, alert, account, sign-in, or Upgrade action was taken.

## Vela comparison

| Behavior | TradingView | Vela before this change | Change |
| --- | --- | --- | --- |
| Placement | Press-drag-release freehand stroke; tool remains armed | Already used the shared freehand capture state machine | Kept existing placement flow |
| Data | Sampled path follows chart time and price | `Freehand` already stores sampled time/price anchors through `PathDrawing` | Kept the existing data model |
| Selected handles | Two endpoint handles were visible | No handles were exposed for Brush | Added handles for the first and last sampled points; the second handle maps to the final anchor |
| Stroke rendering | One thin continuous stroke | The common segment painter stroked each sampled segment separately | Brush now paints one round-capped, round-joined path |
| Color/width | 100% opacity, 2 px default; width menu 1–4 px | Existing theme-token color and 2 px default | No default color/width change |
| Settings and visibility | Includes line endpoints, Background, and the listed interval controls | Uses generic line/text fields and generic timeframe visibility | Remains a known parity gap |
| Floating toolbar and actions | Color, width, settings, lock, remove, More; More includes order, interval visibility, clone, copy, hide | Uses Vela's shared drawing toolbar | Remaining action parity was not implemented in this Brush slice |

Relevant Vela code before the change was `src/core/drawings/types/Freehand.ts`, `src/core/drawings/types/PathDrawing.ts`, `src/renderers/native/drawings/DrawingInteraction.ts`, and `src/renderers/native/drawings/DrawingPainter.ts`. The drawing's data remains a list of chart time/price anchors, not stored screen pixels.

## Verification and cleanup

- Two Brush test strokes were created while inspecting behavior. Both were individually removed from the Object Tree; no bulk removal was used.
- The Object Tree was rechecked and restored to the exact four-row continuation baseline above. Existing chart annotations were left untouched.
- Vela smoke in a fresh local playground confirmed Brush placement, two visible endpoint handles, 2 px toolbar width, endpoint drag, and whole-body drag. The test stroke was individually removed; Vela's tree returned to `MAIN CHART`, `BTCUSDT`, `Volume`.
- Capture shown by Computer Use was 1180×810 image pixels. DPI/scale was not revalidated for this capture; no logical-pixel measurements are claimed.
- Screenshot bytes could not be persisted to this repository in this session.

## Known gaps

- A curved stroke and live rubber-band preview were not observed. The straight test gesture does not establish full curve sampling parity.
- Handle appearance was observed, but dragging each endpoint and dragging the body were not tested in TradingView. Vela endpoint drag behavior is based on the visible endpoint handles and still needs a UI comparison.
- Exact start/end style control names and Background behavior remain unknown. Settings, Coordinates, and Visibility tabs were not exhaustively traversed.
- Right-click, Delete, Escape during capture, snap, Shift/Ctrl/Alt, zoom/pan stability, timeframe changes, and edge/future-space cases remain unverified.
- TradingView screenshots were not saved as files, and capture DPI/scale was not calibrated for this continuation.
- Vela settings and interval visibility remain generic rather than fully matching TradingView.
