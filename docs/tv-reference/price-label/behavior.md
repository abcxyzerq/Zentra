# Price label — TradingView reference and Vela comparison

## Identity and gesture

- TradingView favorite tooltip: **Price label**. No shortcut was shown.
- One click creates a selected label at one bar/time and price anchor. The observed Coordinates row was price `27314.44`, bar `304`.
- The visible tag points left toward the anchor and displays the anchor price. Escape deselected it and hid the drawing toolbar.
- Rubber-band preview, tool persistence after placement, Escape while still placing, and modifier-key behavior were not established.

## States and interactions

- The selected object exposes a drawing toolbar. Its lock toggle showed Lock/Unlock. More exposed visual ordering, interval visibility, clone, copy, and hide actions.
- Hide could be reversed from the Object Tree. The test object was removed individually; no bulk-delete action was used.
- Handle count/shape/size, hover and drag cursors, crosshair state, body/handle dragging, opposite-edge behavior, minimum size, right-click menu, clone, copy, pan/zoom anchoring, and snap state were not verified.
- The object was tested with visibility set to current interval only: it remained visible on the 5-minute chart, disappeared on 1-minute, and returned on 5-minute. Visibility was restored to All intervals.

## Settings and toolbar

- Style exposed text color, font size, background, and border. The observed default size was 14; the size menu contained `8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40`.
- The color controls showed 100% opacity in this user-customized chart. Colors are not treated as defaults.
- Coordinates contained one `(price, bar)` point row. Visibility included Ticks, Seconds, Minutes, Hours, Days, Weeks, Months, and Ranges; observed bounds were Seconds 1–59, Minutes 1–59, Hours 1–24, Days 1–366, Weeks 1–52, Months 1–12.
- More exposed Visual order (`Bring to front`, `Send to back`, `Bring forward`, `Send backward`), Visibility on intervals (`Current interval and above`, `Current interval and below`, `Current interval only`, `All intervals`), `Clone Ctrl + Drag`, `Copy Ctrl + C`, and `Hide`.
- Settings dialogs were canceled. Color palettes were opened and dismissed without changing a value. No default/template was saved.
- Exact font-size, coordinate, opacity bounds beyond the observed value, settings tabs not listed above, and toolbar tooltip strings remain unverified.

## Vela implementation and difference

- Model: `src/core/drawings/types/PriceLabel.ts` extends one-anchor `PinnedLabel`; anchor data is time/price. Registry: `src/core/drawings/registry.ts`.
- Render: `src/renderers/native/drawings/DrawingPainter.ts` paints the price tag using the chart formatter and theme colors. Hit-test and bounds come from `PinnedLabel.ts`.
- Settings: the drawing schema feeds `DrawingSettingsPopup.ts` and `DrawingSettingsPanel.ts`; selection actions use the shared drawing toolbar.
- Vela already created the tool with one click and displayed a selected drawing row. Its settings include line color/width/style, fill and text colors, bold/italic, a Points row, and Show on presets.
- This change adds the observed TradingView numeric font-size ladder to Price Label and makes its hit box cover the centered tag, pointer, grouping separators, and small-price precision. The legacy `normal` default still resolves to 14 px.
- Vela's More menu currently offers Duplicate, Bring to front, Send to back, and Reset settings. It does not match TradingView's interval submenu, Clone/Copy/Hide menu. Vela's interval presets and Points row also do not reproduce TradingView's full Visibility and Coordinates tabs.
- Smoke test: placed one Price Label in future chart space, opened the text-size menu, selected 18, and verified 18 was highlighted. Removed that drawing and verified Object Tree returned to `MAIN CHART`, `BTCUSDT`, `Volume`.

## Measurements and evidence

- TradingView continuation capture: 1180×810 screenshot pixels. Recorded Windows display scale: 192 DPI / 200%, so logical scale is 0.5. No geometric measurements were made from this capture.
- Vela capture: 1435×900 screenshot pixels; DPI/scale was not verified. No pixel measurements were made.
- Computer Use screenshots were observed, but their image bytes could not be saved under this folder in this session.

## UNVERIFIED

- Shortcut; preview; post-placement active state; active-tool Escape; Shift/Ctrl/Alt; magnet/snap; hover cursor and crosshair; all drag/resize states; right-click menu; clone/copy behavior; exact handles/layers/pixel sizes; timeframe persistence beyond the tested 5m/1m pair; and future-edge clipping.
- Full settings range/units and each toolbar tooltip/submenu option.

## Known gaps

- Drawing-specific context menu and toolbar parity remain incomplete. Vela has no TradingView-equivalent visibility submenu, Clone Ctrl+Drag, Copy, or Hide on this toolbar.
- Vela's interval presets and single Points row are a partial counterpart to TradingView's per-unit visibility controls and Coordinates tab.
- Right-edge tag placement was used for smoke testing, but the label body was partly clipped by the plot edge; exact TradingView edge behavior was not compared.
- Colors are theme/style-token driven; they are not copied from the user's TradingView colors.
