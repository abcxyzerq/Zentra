# Vela drawing architecture

- `src/core/drawings/Drawing.ts` owns the renderer-neutral `Drawing` model, `DrawingTypeKey`, anchor schemas, time/price anchors, visibility, settings patches, and JSON serialization.
- `src/core/drawings/registry.ts` registers each drawing type; `toolbar.ts` places registered tools in the drawing-tool flyouts. `DrawingController` stores, restores, orders, and emits drawing intents.
- `src/renderers/native/drawings/DrawingInteraction.ts` handles placement, hover, hit testing, handle/body drags, snap, and selection. Each drawing supplies its own `hitTest`, `hitHandle`, `handlePoints`, `bounds`, and `dragHandle` geometry.
- `src/core/drawings/geometry.ts` defines `Projector`: time/price to pixel transforms plus optional OHLCV access. `src/renderers/native/drawings/Projector.ts` adapts the native coordinate system and bar-range access.
- `src/renderers/native/drawings/DrawingPainter.ts` dispatches drawing classes and paints them on the native Canvas 2D drawing layer. Selection handles, labels, and placement previews share this layer.
- `DrawingSettingsPanel.ts` builds the settings dialog from each model's schema and rich sections in `DrawingSettingsSections.ts`; generic coordinate and timeframe-visibility folds use each anchor schema and `showOn`.
- `FixedRangeVolumeProfile.ts` contains the shared profile computation and the two-anchor FRVP model. It estimates volume by adding a bar's full volume to each row containing one of its OHLC prices, splits direction by close versus open, then derives POC and value area. `AnchoredVwap.ts` demonstrates one-anchor accumulation through the newest available bar.

Anchored Volume Profile is registered as a distinct one-anchor subclass of the existing profile model. It reuses the FRVP computation, data projector, Canvas painter, selection, settings, and serialization paths; its anchor determines the start time, while the end follows the newest available bar.
