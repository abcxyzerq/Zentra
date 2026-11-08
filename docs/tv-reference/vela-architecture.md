# Vela drawing architecture

## Data and persistence

- src/core/drawings/Drawing.ts defines the serializable drawing model: type, paneId, anchors, style, optional text and per-type props, lock/visibility, z-order, and timeframe visibility.
- src/core/drawings/geometry.ts defines DrawingPoint as epoch-millisecond time plus price. Pixel coordinates are derived, not persisted.
- src/core/drawings/registry.ts maps drawing type IDs to labels, default style, constructors, and tool metadata.
- src/core/drawings/DrawingStore.ts, DrawingsDocument.ts, and DrawingHistory.ts own collection state, document serialization, and undo/redo.
- src/core/drawings/DrawingController.ts is the core authority for tool arming, mutations, favorites, history, settings, and drawing events.

## Input, preview, and hit testing

- src/renderers/native/drawings/UserDrawingController.ts adapts pointer/keyboard input and toolbar interactions to drawing intents.
- src/renderers/native/drawings/DrawingInteraction.ts owns the placement/selection/drag state machine. Placement modes are click-per-anchor, press-drag-release, and freehand. It emits a draft while placing and create/edit/select intents when completed.
- src/core/drawings/hittest.ts and each drawing type implement hit tests and handle positions; DrawingHitTester.ts searches visible drawings from topmost to bottommost.
- Magnet modes are off/weak/strong and resolve anchors against OHLC bars. Shift angle-snaps two-point line tools.

## Rendering and tool chrome

- src/renderers/native/drawings/Projector.ts converts between time/price and renderer pixels using the live time/price scales.
- src/renderers/native/drawings/DrawingPainter.ts paints user drawings and selection/hover handles on the native canvas.
- src/renderers/native/drawings/DrawingSettingsPopup.ts, DrawingSettingsPanel.ts, and DrawingSettingsSections.ts expose drawing controls.
- src/renderers/native/drawings/DrawingToolbar.ts builds the docked drawing toolbar, tool flyouts, magnet, stay-in-drawing-mode, and shortcuts.
- src/core/drawings/toolbar.ts and src/widget/tool-shortcuts.ts define the toolbar model and key bindings.

## Trendline touch points

- Model/geometry: src/core/drawings/types/TrendLine.ts
- Type registration/defaults: src/core/drawings/registry.ts
- Placement/handles: src/renderers/native/drawings/DrawingInteraction.ts
- Rendering: src/renderers/native/drawings/DrawingPainter.ts
- Settings and selection actions: src/renderers/native/drawings/DrawingSettingsPanel.ts, DrawingSettingsPopup.ts
- Existing targeted tests: test/drawings-lines.test.ts, test/drawings-trendline-extend.test.ts, test/drawings-interaction.test.ts, test/drawing-geometry.test.ts

## Rectangle touch points

- Model/anchors/settings: `src/core/drawings/types/Box.ts` (two time/price corners, eight handles, persisted midline and extension flags, drag placement).
- Type registration/defaults: `src/core/drawings/registry.ts`.
- Placement and preview: `src/renderers/native/drawings/DrawingInteraction.ts` reads each drawing's `placementMode()`; Box overrides the default click-per-anchor mode with press-drag-release.
- Rendering and selection bounds: `src/renderers/native/drawings/DrawingPainter.ts` paints the box, dashed midpoint, and optional chart-edge extensions.
- Settings are generated from the type schema through `DrawingSettingsPopup.ts`, `DrawingSettingsPanel.ts`, and `DrawingSettingsSections.ts`.
- Targeted tests: `test/drawings-box-handles.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-interaction.test.ts`.

## Fib retracement touch points

- Model and price interpolation: `src/core/drawings/types/FibRetracement.ts` overrides `FibLevels.levelPrice`; the `logScale` flag is persisted with the drawing props.
- Shared level projection, price range, and fill bands: `src/core/drawings/types/FibLevels.ts` calls the override for each enabled ratio and derives pixel positions through `Projector`.
- Settings UI: `src/renderers/native/drawings/DrawingSettingsPanel.ts` exposes the retracement-only log-scale toggle; English/Vietnamese catalogs carry its label.
- Targeted tests: `test/drawings-fib.test.ts` covers logarithmic interpolation, legacy linear fallback, and serialization; `test/drawings-settings-panel.test.ts` covers the toggle.

## Position tool touch points

- `src/core/drawings/types/PositionTool.ts` stores entry, stop, and target as time/price anchors. `onPlaced()` converts the observed default pixel dimensions to data coordinates; four screen handles edit the three prices and the shared right edge.
- `position` and `shortposition` are distinct registry/tool keys backed by the same `PositionTool`; each new placement sets the matching default reward direction while persisted anchors remain time/price data.
- `DrawingInteraction.ts` finalizes click-placement tools at `anchorSchema().max`, then invokes `onPlaced()` before creating the drawing. `DrawingPainter.ts` paints the reward/risk zones and selection handles.
- `DrawingSettingsPanel.ts`, `DrawingSettingsPopup.ts`, and `DrawingSettingsSections.ts` expose position controls; the toolbar and generic interval visibility actions use the shared drawing chrome.
- Targeted coverage: `test/drawings-measure.test.ts` covers position geometry, settings, and handles; `test/drawings-interaction.test.ts` covers one-click placement.

## Path touch points

- `Path.ts` uses the shared `PathDrawing` geometry from `PathDrawing.ts`; anchors are epoch-millisecond time plus price, projected only for drawing and hit-testing.
- `DrawingInteraction.ts` places variable-length paths by clicks and finishes on double-click; `DrawingPainter.ts` paints each segment, endpoint arrows, and selected vertex handles.
- `Path` exposes line cosmetics, start/end arrow controls, optional text, and the generic timeframe visibility actions. `Polyline` and freehand tools continue to use the shared base without Path's arrow controls.
- Targeted coverage: `test/drawings-path.test.ts`, `test/drawings-painter.test.ts`, and `test/drawings-interaction.test.ts`.

## Price Label touch points

- `PriceLabel.ts` is a one-anchor time/price drawing over the shared `PinnedLabel` geometry. Its schema carries the observed numeric font-size ladder.
- `DrawingPainter.ts` paints the left-pointing formatted-price tag; `PinnedLabel.ts` supplies hit-test/selection bounds and the anchor handle.
- `DrawingSettingsPopup.ts` and `DrawingSettingsPanel.ts` read the Price Label size options from its schema. `drawing-geometry.ts` resolves numeric drawing text sizes.
- Targeted coverage: `test/drawings-annotations.test.ts` checks options, serialization, and hit-box geometry; `test/drawings-painter.test.ts` checks numeric font rendering; `test/drawings-interaction.test.ts` covers shared one-anchor placement.

The Graphify skill recommends direct source search for a focused lookup; no persistent graph was built.
