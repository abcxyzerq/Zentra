# Trendline behavior

## Reference environment and identity

- TradingView Desktop 3.5.0.8375; `BLACKBULL:NAS100`, 5-minute chart.
- Favorite tooltip: **Trendline**. The tooltip showed no shortcut.
- Screen capture: 1440×900; window DPI 192, Windows scale 200%; convert screenshot coordinates to logical pixels by multiplying by 0.5.
- Test anchors were placed in unused future chart space at capture pixels (850, 230) and (920, 265), approximately (425, 115) and (460, 132.5) logical px. Coordinates dialog showed 27378.50 / bar 303 and 27349.87 / bar 311.

## Placement and selection

- Two anchors, placed by two clicks. The first click created a draft row; the second committed the line. The tool disarmed after placement (one-shot) and the completed drawing stayed selected.
- Default line is solid, 1 px per the floating toolbar, with neither end extended. The line stores time/price anchors and follows them when the chart zoom changes.
- Selected state has two hollow circular handles at the endpoints, crosshair guides through the pointer, and a floating toolbar. Handle pixel diameter and hover cursor were not measured precisely.
- Dragging the body translated both anchors; dragging either handle moved only that endpoint. Reverse drags restored the original geometry.
- One zoom-in wheel notch moved the stored line outside the viewport; reversing the notch restored the view and line. The attempted pan produced no observable viewport change.
- Magnet appeared unhighlighted (likely off); no controlled snap-on/snap-off test was performed.

## Floating toolbar and context menu

- Controls observed, in order: line color, text color, width, line style, settings, create alert, lock, remove, more.
- Width choices: 1, 2, 3, 4 px. Styles: Line (solid), Dashed, Dotted. Temporary width/style changes were restored before leaving.
- Create alert opened a dialog for NAS100 / 5m / Price / Crossing / Trendline, with Trigger Once selected, expiration Dec 8 2026 15:29, message “NAS100, 5 Crossing trendline”, App and Toasts notifications. Dialog was canceled; no alert was created.
- Lock was toggled and unlocked again. Remove was used only for this test object.
- More > Visual order offered Bring to front, Send to back, Bring forward, Send backward. Visibility on intervals offered Current interval and above, below, only, and All intervals. No option was applied.
- Right-click menu: Add alert on trendline… (Alt+A); Template >; Visual order >; Visibility on intervals >; Object tree; Clone (Ctrl+Drag); Copy (Ctrl+C); Lock; Hide; Remove (Del); Settings…. Template submenu showed Save as…, Apply default, and existing personal templates; none was selected.

## Settings dialog

- Style defaults: no extension; middle point off; price labels off; Stats Hidden; stats position Right; Always show stats off. Color is user-customized and excluded from visual matching.
- Extension offers left and right independently. Temporary unsaved checkbox changes were canceled.
- Stats choices: Price range, Percent change, Change in pips, Bars range, Date/time range, Distance, Angle.
- Text tab: text color; font size 16 default; Bold and Italic; Add text; vertical Top/Middle/Bottom; horizontal Left/Center/Right; template. Available sizes: 8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40. Bold/Italic default state was visually ambiguous.
- Coordinates showed both anchors as price and bar index: 27378.50 / 303 and 27349.87 / 311.
- Visibility checkboxes were enabled for Ticks, seconds 1–59, minutes 1–59, hours 1–24, days 1–366, weeks 1–52, months 1–12, and Ranges.
- Every settings dialog was canceled. No default/template was saved.

## Vela comparison and implementation

| Behavior | TradingView | Vela before change | Change / remaining gap |
|---|---|---|---|
| Type and placement | Two-point click-click; one-shot | `trendline`, two free time/price anchors; one-shot | Match observed placement model |
| Default line width | 1 px | 2 px in the prior installed build | Registry default changed to 1 px; the clean Vela dev build then rendered a new line with the toolbar showing 1 px; focused test added |
| Handles | Two hollow endpoint circles | Two endpoint handles; painter radius 4.5 px | Similar shape/count; exact size not compared at equal zoom/DPI |
| Settings | Style, Text, Coordinates, Visibility; stats and middle point | Style/Points/Show on; no stats/middle-point/price-label controls | Major settings gap remains |
| Drawing context menu | Clone/copy/order/visibility/lock/hide/remove/settings | Right-click chart showed general chart menu, not drawing-specific menu | Context menu parity remains |
| Drawing toolbar | Floating toolbar includes alert, remove, lock, and more | Vela floating toolbar and settings exist; exact control parity not verified | Needs a dedicated UI comparison |
| Anchoring/editing | Body moves line; each endpoint moves independently | Same gestures worked in Vela; data model stores time/price | Match on tested gestures |

Vela touchpoints: `src/core/drawings/types/TrendLine.ts`, `src/core/drawings/registry.ts`, `src/renderers/native/drawings/DrawingInteraction.ts`, `DrawingPainter.ts`, `DrawingSettingsPanel.ts`, `DrawingSettingsPopup.ts`; tests in `test/drawings-trendline-extend.test.ts` and `test/drawings-interaction.test.ts`. A new Trendline in the clean Vela dev window displayed 1 px after the change. That test line was removed through its own floating-toolbar trash button; the dev chart returned to no drawings.

## Cleanup and evidence

- Removed only the test Trendline via its selected Object Tree row. The tree returned to the baseline five rows: chart, three indicators, and the pre-existing Rectangle. The Rectangle was not changed.
- Favorite configuration, templates, account, trading, alert, and chart settings were not saved or changed.
- CUA screenshots were captured after UI actions, but this session could not persist their image bytes into `docs/tv-reference/`; `progress.json` records that limitation.

## UNVERIFIED / Known gaps

- Rubber-band preview (API has no hover-only pointer move), Shift/Ctrl/Alt effects, magnet snapping, exact cursor states and handle dimensions, timeframe visibility behavior, future-edge/minimum-length cases, and reliable pan.
- Vela lacks observed Stats, middle-point, price-label, and interval-specific visibility parity. Its drawing-specific context menu is not implemented/verified.
- Floating toolbar action order and all settings tabs/controls were not exhaustively replayed on Vela.
