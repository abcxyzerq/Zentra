import { msg } from '../i18n/message';
import { textOf } from '../i18n/text';
import type { MessageLike, Translator } from '../i18n/types';
import { Drawing, type DrawingTypeKey, type SerializedDrawing } from './Drawing';
import type { DrawingStyle } from './style';
import { DEFAULT_DRAWING_COLOR } from './style';
import { LINE_ICON, HLINE_ICON, VLINE_ICON, RAY_ICON, HRAY_ICON, EXTLINE_ICON, CROSSLINE_ICON, INFOLINE_ICON, TRENDANGLE_ICON, PARALLEL_ICON, DISJOINT_ICON, FLATTOP_ICON, REGRESSION_ICON, PITCHFORK_ICON, SCHIFF_ICON, MODSCHIFF_ICON, INSIDE_ICON, BOX_ICON, TEXT_ICON, CALLOUT_ICON, NOTE_ICON, PRICE_NOTE_ICON, COMMENT_ICON, PRICE_LABEL_ICON, SIGNPOST_ICON, ARROW_ICON, ELLIPSE_ICON, TRIANGLE_ICON, POLYLINE_ICON, FREEHAND_ICON, HIGHLIGHTER_ICON, CIRCLE_ICON, ROTRECT_ICON, PATH_ICON, ARC_ICON, CURVE_ICON, ARROW_UP_ICON, ARROW_DOWN_ICON, FLAG_MARK_ICON, ICON_STAMP_ICON, FIB_RETRACE_ICON, FIB_EXTEND_ICON, FIB_TREND_ICON, FIB_FAN_ICON, FIB_TZ_ICON, FIB_CHANNEL_ICON, FIB_SPEEDFAN_ICON, FIB_TRENDTIME_ICON, FIB_CIRCLES_ICON, FIB_ARCS_ICON, FIB_WEDGE_ICON, FIB_SPIRAL_ICON, GANN_FAN_ICON, GANN_BOX_ICON, GANN_SQUARE_ICON, DEDEKIND_ICON, SONIC_ICON, SUPERSONIC_ICON, GOLDEN_SONIC_ICON, GOLDEN_SUPERSONIC_ICON, XABCD_ICON, ABCD_ICON, ELLIOTT_IMPULSE_ICON, ELLIOTT_CORRECTION_ICON, HEAD_SHOULDERS_ICON, HARMONIC_ICON, MEASURE_ICON, POSITION_ICON, SHORT_POSITION_ICON, MAGNIFIER_ICON, VWAP_ICON, AVP_ICON, FRVP_ICON, FVG_ICON, ORDER_BLOCK_ICON, LIQUIDITY_ICON } from './icons';
import { ACCENT, BEARISH, BULLISH, INFO, MARKER, NEUTRAL, WARNING } from '../palette';
import { TrendLine } from './types/TrendLine';
import { HorizontalLine } from './types/HorizontalLine';
import { Ray } from './types/Ray';
import { ExtendedLine } from './types/ExtendedLine';
import { VerticalLine } from './types/VerticalLine';
import { HorizontalRay } from './types/HorizontalRay';
import { CrossLine } from './types/CrossLine';
import { InfoLine } from './types/InfoLine';
import { TrendAngle } from './types/TrendAngle';
import { Box } from './types/Box';
import { TextLabel } from './types/TextLabel';
import { Note } from './types/Note';
import { PriceLabel } from './types/PriceLabel';
import { Callout } from './types/Callout';
import { PriceNote } from './types/PriceNote';
import { Comment } from './types/Comment';
import { Signpost } from './types/Signpost';
import { ParallelChannel } from './types/ParallelChannel';
import { DisjointChannel } from './types/DisjointChannel';
import { FlatTopBottom } from './types/FlatTopBottom';
import { RegressionChannel } from './types/RegressionChannel';
import { AnchoredVwap } from './types/AnchoredVwap';
import { AnchoredVolumeProfile } from './types/FixedRangeVolumeProfile';
import { FixedRangeVolumeProfile } from './types/FixedRangeVolumeProfile';
import { Pitchfork } from './types/Pitchfork';
import { SchiffPitchfork } from './types/SchiffPitchfork';
import { ModifiedSchiffPitchfork } from './types/ModifiedSchiffPitchfork';
import { InsidePitchfork } from './types/InsidePitchfork';
import { Arrow } from './types/Arrow';
import { Ellipse } from './types/Ellipse';
import { Triangle } from './types/Triangle';
import { Polyline } from './types/Polyline';
import { Freehand } from './types/Freehand';
import { Highlighter } from './types/Highlighter';
import { Circle } from './types/Circle';
import { RotatedRect } from './types/RotatedRect';
import { Path } from './types/Path';
import { Arc } from './types/Arc';
import { Curve } from './types/Curve';
import { ArrowMarkUp, ArrowMarkDown } from './types/ArrowMark';
import { FlagMark, IconStamp } from './types/GlyphStamp';
import { FibRetracement } from './types/FibRetracement';
import { FibExtension } from './types/FibExtension';
import { FibExtensionTrend } from './types/FibExtensionTrend';
import { FibFan } from './types/FibFan';
import { FibTimeZones } from './types/FibTimeZones';
import { FibChannel } from './types/FibChannel';
import { FibSpeedFan } from './types/FibSpeedFan';
import { TrendFibTime } from './types/TrendFibTime';
import { FibCircles } from './types/FibCircles';
import { FibArcs } from './types/FibArcs';
import { FibWedge } from './types/FibWedge';
import { FibSpiral } from './types/FibSpiral';
import { GannFan } from './types/GannFan';
import { GannBox } from './types/GannBox';
import { GannSquare } from './types/GannSquare';
import { DedekindTessellation } from './types/DedekindTessellation';
import { Sonic, Supersonic } from './types/MachFigure';
import { GoldenSonic, GoldenSupersonic } from './types/GoldenMach';
import { XABCD } from './types/XABCD';
import { ABCDPattern } from './types/ABCDPattern';
import { ElliottImpulse } from './types/ElliottImpulse';
import { ElliottCorrection } from './types/ElliottCorrection';
import { HeadShoulders } from './types/HeadShoulders';
import { Gartley } from './types/Gartley';
import { Bat } from './types/Bat';
import { Butterfly } from './types/Butterfly';
import { Crab } from './types/Crab';
import { Shark } from './types/Shark';
import { Cypher } from './types/Cypher';
import { DatePriceRange } from './types/DatePriceRange';
import { LongPosition, ShortPosition } from './types/PositionTool';
import { Magnifier } from './types/Magnifier';
import { FairValueGap } from './types/FairValueGap';
import { OrderBlock } from './types/OrderBlock';
import { Liquidity } from './types/Liquidity';

/** What a drawing type contributes to the toolbar + factory (renderer-neutral). */
export interface DrawingTypeMeta {
    type: DrawingTypeKey;
    /** Toolbar group id (e.g. `'lines'`, `'shapes'`, `'annotations'`). */
    group: string;
    /** The tool's name (toolbar, settings, object tree); a message reads in the chart's language. */
    label: MessageLike;
    /** Inline SVG markup for the toolbar button — no DOM, renderer paints it. */
    icon: string;
    defaultStyle: DrawingStyle;
    /** The tool's body REPLACES the series pixels inside its area (an opaque inset): a fresh
     *  instance then starts ABOVE the pane's series stack instead of just under the candles —
     *  under them its content would be buried. The user can still reorder it afterwards. */
    coversSeries?: boolean;
    /** One short sentence prompting the placement gesture, shown by the renderer at the
     *  bottom of the chart while the tool is armed and no placement has started yet. */
    placementHint?: MessageLike;
    /** Build an instance from a (partial) serialized record. Serves create + deserialize. */
    create(init: Partial<SerializedDrawing> & { paneId: string }): Drawing;
}

const REGISTRY = new Map<string, DrawingTypeMeta>();

/** Register (or replace) a drawing type. Built-ins register at module load; new
 *  types (fibs/patterns) call this — no base/port/facade change. */
export function registerDrawingType(meta: DrawingTypeMeta): void {
    REGISTRY.set(meta.type, meta);
}

/** A registered type as the read APIs hand it out: its label and hint as plain text. */
export type ResolvedDrawingTypeMeta = DrawingTypeMeta & { label: string; placementHint?: string };

function resolved(meta: DrawingTypeMeta, i18n: Translator | undefined): ResolvedDrawingTypeMeta {
    if (typeof meta.label === 'string' && (meta.placementHint === undefined || typeof meta.placementHint === 'string')) return meta as ResolvedDrawingTypeMeta;
    const out: ResolvedDrawingTypeMeta = { ...meta, label: textOf(i18n, meta.label), placementHint: undefined };
    if (meta.placementHint !== undefined) out.placementHint = textOf(i18n, meta.placementHint);
    else delete out.placementHint;
    return out;
}

/** A registered drawing type, its label and hint in `i18n`'s language (English without one). */
export function getDrawingType(type: string, i18n?: Translator): ResolvedDrawingTypeMeta | undefined {
    const meta = REGISTRY.get(type);
    return meta ? resolved(meta, i18n) : undefined;
}

/** Every registered drawing type, labels in `i18n`'s language (English without one). */
export function drawingTypes(i18n?: Translator): ResolvedDrawingTypeMeta[] {
    return [...REGISTRY.values()].map((meta) => resolved(meta, i18n));
}

/** A registered type exactly as registered, its label still a message. */
export function drawingTypeEntry(type: string): DrawingTypeMeta | undefined {
    return REGISTRY.get(type);
}

/** Every registered type exactly as registered. */
export function drawingTypeEntries(): DrawingTypeMeta[] {
    return [...REGISTRY.values()];
}

/** Build a fresh drawing of `type` on `paneId`, seeding the type's default style. */
export function createDrawing(type: DrawingTypeKey, init: Partial<SerializedDrawing> & { paneId: string }): Drawing | null {
    const meta = REGISTRY.get(type);
    if (!meta) return null;
    // Merge any caller style onto the type's default so a partial override keeps the
    // rest (e.g. a box keeps its default fill when only the line color is set), and an
    // absent/undefined style doesn't clobber the default.
    const style = { ...meta.defaultStyle, ...(init.style ?? {}) };
    return meta.create({ ...init, style });
}

/**
 * Restore a drawing's cosmetics + type extras to the type's factory defaults.
 * Keeps identity / geometry / lock / visibility / z-order, and preserves typed
 * text content (`text.value`) when the type seeds a text block.
 */
export function resetDrawingSettings(drawing: Drawing): void {
    const fresh = createDrawing(drawing.type, { paneId: drawing.paneId });
    if (!fresh) return;
    drawing.style = { ...fresh.style };
    const keptValue = drawing.text?.value;
    if (fresh.text) {
        drawing.text = { ...fresh.text };
        if (keptValue !== undefined) drawing.text.value = keptValue;
    } else {
        // Drop lazily-created text styling (e.g. measure-box label color/size).
        drawing.text = undefined;
    }
    const props = fresh.serialize().props;
    if (props !== undefined) drawing.applyProps(props);
}

/** Rehydrate a {@link Drawing} from a plain record, or null for an unknown type. */
export function deserializeDrawing(doc: SerializedDrawing): Drawing | null {
    const meta = REGISTRY.get(doc.type);
    return meta ? meta.create(doc) : null;
}

// ── built-in lean-core types ──

registerDrawingType({
    type: 'trendline',
    group: 'lines',
    label: msg('drawing.trendline.label', 'Trend Line'),
    icon: LINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new TrendLine(init),
});

registerDrawingType({
    type: 'hline',
    group: 'lines',
    label: msg('drawing.hline.label', 'Horizontal Line'),
    icon: HLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new HorizontalLine(init),
});


registerDrawingType({
    type: 'ray',
    group: 'lines',
    label: msg('drawing.ray.label', 'Ray'),
    icon: RAY_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new Ray(init),
});


registerDrawingType({
    type: 'extendedline',
    group: 'lines',
    label: msg('drawing.extendedline.label', 'Extended Line'),
    icon: EXTLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new ExtendedLine(init),
});

registerDrawingType({
    type: 'vline',
    group: 'lines',
    label: msg('drawing.vline.label', 'Vertical Line'),
    icon: VLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new VerticalLine(init),
});

registerDrawingType({
    type: 'hray',
    group: 'lines',
    label: msg('drawing.hray.label', 'Horizontal Ray'),
    icon: HRAY_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new HorizontalRay(init),
});

registerDrawingType({
    type: 'crossline',
    group: 'lines',
    label: msg('drawing.crossline.label', 'Cross Line'),
    icon: CROSSLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new CrossLine(init),
});

registerDrawingType({
    type: 'infoline',
    group: 'lines',
    label: msg('drawing.infoline.label', 'Info Line'),
    icon: INFOLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new InfoLine(init),
});

registerDrawingType({
    type: 'trendangle',
    group: 'lines',
    label: msg('drawing.trendangle.label', 'Trend Angle'),
    icon: TRENDANGLE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new TrendAngle(init),
});

registerDrawingType({
    type: 'box',
    group: 'shapes',
    label: msg('drawing.box.label', 'Rectangle'),
    icon: BOX_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}26` },
    create: (init) => new Box(init),
});

registerDrawingType({
    type: 'text',
    group: 'annotations',
    label: msg('drawing.text.label', 'Text'),
    icon: TEXT_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new TextLabel(init),
});


registerDrawingType({
    type: 'callout',
    group: 'annotations',
    label: msg('drawing.callout.label', 'Callout'),
    icon: CALLOUT_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new Callout(init),
});


registerDrawingType({
    type: 'note',
    group: 'annotations',
    label: msg('drawing.note.label', 'Note'),
    icon: NOTE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new Note(init),
});

registerDrawingType({
    type: 'pricenote',
    group: 'annotations',
    label: msg('drawing.pricenote.label', 'Price Note'),
    icon: PRICE_NOTE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new PriceNote(init),
});

registerDrawingType({
    type: 'comment',
    group: 'annotations',
    label: msg('drawing.comment.label', 'Comment'),
    icon: COMMENT_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new Comment(init),
});

registerDrawingType({
    type: 'pricelabel',
    group: 'annotations',
    label: msg('drawing.pricelabel.label', 'Price Label'),
    icon: PRICE_LABEL_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new PriceLabel(init),
});

registerDrawingType({
    type: 'signpost',
    group: 'annotations',
    label: msg('drawing.signpost.label', 'Signpost'),
    icon: SIGNPOST_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}d9` },
    create: (init) => new Signpost(init),
});

// ── lines & channels ──

registerDrawingType({
    type: 'parallelchannel',
    group: 'channels',
    label: msg('drawing.parallelchannel.label', 'Parallel Channel'),
    icon: PARALLEL_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new ParallelChannel(init),
});

registerDrawingType({
    type: 'disjointchannel',
    group: 'channels',
    label: msg('drawing.disjointchannel.label', 'Disjoint Channel'),
    icon: DISJOINT_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new DisjointChannel(init),
});


registerDrawingType({
    type: 'flattopbottom',
    group: 'channels',
    label: msg('drawing.flattopbottom.label', 'Flat Top/Bottom'),
    icon: FLATTOP_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new FlatTopBottom(init),
});


registerDrawingType({
    type: 'regressionchannel',
    group: 'channels',
    label: msg('drawing.regressionchannel.label', 'Linear Regression'),
    icon: REGRESSION_ICON,
    defaultStyle: { lineColor: NEUTRAL, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new RegressionChannel(init),
});

registerDrawingType({
    type: 'pitchfork',
    group: 'pitchforks',
    label: msg('drawing.pitchfork.label', 'Pitchfork'),
    icon: PITCHFORK_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new Pitchfork(init),
});


registerDrawingType({
    type: 'schiffpitchfork',
    group: 'pitchforks',
    label: msg('drawing.schiffpitchfork.label', 'Schiff Pitchfork'),
    icon: SCHIFF_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new SchiffPitchfork(init),
});

registerDrawingType({
    type: 'modifiedschiffpitchfork',
    group: 'pitchforks',
    label: msg('drawing.modifiedschiffpitchfork.label', 'Modified Schiff Pitchfork'),
    icon: MODSCHIFF_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new ModifiedSchiffPitchfork(init),
});

registerDrawingType({
    type: 'insidepitchfork',
    group: 'pitchforks',
    label: msg('drawing.insidepitchfork.label', 'Inside Pitchfork'),
    icon: INSIDE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new InsidePitchfork(init),
});

// ── shapes & annotations ──

registerDrawingType({
    type: 'arrow',
    group: 'shapes',
    label: msg('drawing.arrow.label', 'Arrow'),
    icon: ARROW_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', arrowRight: true },
    create: (init) => new Arrow(init),
});

registerDrawingType({
    type: 'ellipse',
    group: 'shapes',
    label: msg('drawing.ellipse.label', 'Ellipse'),
    icon: ELLIPSE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new Ellipse(init),
});

registerDrawingType({
    type: 'triangle',
    group: 'shapes',
    label: msg('drawing.triangle.label', 'Triangle'),
    icon: TRIANGLE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new Triangle(init),
});


registerDrawingType({
    type: 'polyline',
    group: 'shapes',
    label: msg('drawing.polyline.label', 'Polyline'),
    icon: POLYLINE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new Polyline(init),
});

registerDrawingType({
    type: 'freehand',
    group: 'shapes',
    label: msg('drawing.freehand.label', 'Brush'),
    icon: FREEHAND_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new Freehand(init),
});

registerDrawingType({
    type: 'highlighter',
    group: 'shapes',
    label: msg('drawing.highlighter.label', 'Highlighter'),
    icon: HIGHLIGHTER_ICON,
    // A marker: wide + translucent by default (the alpha in the color is the highlight's see-through).
    defaultStyle: { lineColor: `${MARKER}59`, lineWidth: 14, lineStyle: 'solid' },
    create: (init) => new Highlighter(init),
});


registerDrawingType({
    type: 'circle',
    group: 'shapes',
    label: msg('drawing.circle.label', 'Circle'),
    icon: CIRCLE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}1a` },
    create: (init) => new Circle(init),
});

registerDrawingType({
    type: 'rotatedrect',
    group: 'shapes',
    label: msg('drawing.rotatedrect.label', 'Rotated Rectangle'),
    icon: ROTRECT_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}26` },
    create: (init) => new RotatedRect(init),
});

registerDrawingType({
    type: 'path',
    group: 'shapes',
    label: msg('drawing.path.label', 'Path'),
    icon: PATH_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', arrowLeft: false, arrowRight: true },
    create: (init) => new Path(init),
});

registerDrawingType({
    type: 'arc',
    group: 'shapes',
    label: msg('drawing.arc.label', 'Arc'),
    icon: ARC_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid', fillColor: `${DEFAULT_DRAWING_COLOR}26` },
    create: (init) => new Arc(init),
});

registerDrawingType({
    type: 'curve',
    group: 'shapes',
    label: msg('drawing.curve.label', 'Curve'),
    icon: CURVE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new Curve(init),
});

registerDrawingType({
    type: 'arrowmarkup',
    group: 'shapes',
    label: msg('drawing.arrowmarkup.label', 'Arrow Mark Up'),
    icon: ARROW_UP_ICON,
    defaultStyle: { lineColor: BULLISH, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ArrowMarkUp(init),
});

registerDrawingType({
    type: 'arrowmarkdown',
    group: 'shapes',
    label: msg('drawing.arrowmarkdown.label', 'Arrow Mark Down'),
    icon: ARROW_DOWN_ICON,
    defaultStyle: { lineColor: BEARISH, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ArrowMarkDown(init),
});

// ── stamps (single-click glyph markers) ──

registerDrawingType({
    type: 'flagmark',
    group: 'stamps',
    label: msg('drawing.flagmark.label', 'Flag'),
    icon: FLAG_MARK_ICON,
    defaultStyle: { lineColor: ACCENT, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FlagMark(init),
});

registerDrawingType({
    type: 'iconstamp',
    group: 'stamps',
    label: msg('drawing.iconstamp.label', 'Icon'),
    icon: ICON_STAMP_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new IconStamp(init),
});

// ── fibonacci ──


registerDrawingType({
    type: 'fibretracement',
    group: 'fibonacci',
    label: msg('drawing.fibretracement.label', 'Fib Retracement'),
    icon: FIB_RETRACE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibRetracement(init),
});

registerDrawingType({
    type: 'fibextension',
    group: 'fibonacci',
    label: msg('drawing.fibextension.label', 'Fib Extension'),
    icon: FIB_EXTEND_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibExtension(init),
});


registerDrawingType({
    type: 'fibextensiontrend',
    group: 'fibonacci',
    label: msg('drawing.fibextensiontrend.label', 'Trend-Based Fib Extension'),
    icon: FIB_TREND_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibExtensionTrend(init),
});


registerDrawingType({
    type: 'fibfan',
    group: 'fibonacci',
    label: msg('drawing.fibfan.label', 'Fib Fan'),
    icon: FIB_FAN_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibFan(init),
});

registerDrawingType({
    type: 'fibtimezones',
    group: 'fibonacci',
    label: msg('drawing.fibtimezones.label', 'Fib Time Zones'),
    icon: FIB_TZ_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'dashed' },
    create: (init) => new FibTimeZones(init),
});


registerDrawingType({
    type: 'fibchannel',
    group: 'fibonacci',
    label: msg('drawing.fibchannel.label', 'Fib Channel'),
    icon: FIB_CHANNEL_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibChannel(init),
});

registerDrawingType({
    type: 'fibspeedfan',
    group: 'fibonacci',
    label: msg('drawing.fibspeedfan.label', 'Fib Speed Resistance Fan'),
    icon: FIB_SPEEDFAN_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibSpeedFan(init),
});

registerDrawingType({
    type: 'trendfibtime',
    group: 'fibonacci',
    label: msg('drawing.trendfibtime.label', 'Trend-Based Fib Time'),
    icon: FIB_TRENDTIME_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'dashed' },
    create: (init) => new TrendFibTime(init),
});


registerDrawingType({
    type: 'fibcircles',
    group: 'fibonacci',
    label: msg('drawing.fibcircles.label', 'Fib Circles'),
    icon: FIB_CIRCLES_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibCircles(init),
});

registerDrawingType({
    type: 'fibarcs',
    group: 'fibonacci',
    label: msg('drawing.fibarcs.label', 'Fib Speed Resistance Arcs'),
    icon: FIB_ARCS_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibArcs(init),
});

registerDrawingType({
    type: 'fibwedge',
    group: 'fibonacci',
    label: msg('drawing.fibwedge.label', 'Fib Wedge'),
    icon: FIB_WEDGE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FibWedge(init),
});

registerDrawingType({
    type: 'fibspiral',
    group: 'fibonacci',
    label: msg('drawing.fibspiral.label', 'Fib Spiral'),
    icon: FIB_SPIRAL_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new FibSpiral(init),
});

// ── gann ──

registerDrawingType({
    type: 'gannfan',
    group: 'fibonacci',
    label: msg('drawing.gannfan.label', 'Gann Fan'),
    icon: GANN_FAN_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new GannFan(init),
});

registerDrawingType({
    type: 'gannbox',
    group: 'fibonacci',
    label: msg('drawing.gannbox.label', 'Gann Box'),
    icon: GANN_BOX_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new GannBox(init),
});


registerDrawingType({
    type: 'gannsquare',
    group: 'fibonacci',
    label: msg('drawing.gannsquare.label', 'Gann Square'),
    icon: GANN_SQUARE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new GannSquare(init),
});


registerDrawingType({
    type: 'dedekind',
    group: 'geometry',
    label: msg('drawing.dedekind.label', 'Dedekind Tessellation'),
    icon: DEDEKIND_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new DedekindTessellation(init),
});



registerDrawingType({
    type: 'sonic',
    group: 'geometry',
    label: msg('drawing.sonic.label', 'Sonic'),
    icon: SONIC_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new Sonic(init),
});

registerDrawingType({
    type: 'supersonic',
    group: 'geometry',
    label: msg('drawing.supersonic.label', 'Supersonic'),
    icon: SUPERSONIC_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new Supersonic(init),
});



registerDrawingType({
    type: 'goldensonic',
    group: 'geometry',
    label: msg('drawing.goldensonic.label', 'Golden Sonic'),
    icon: GOLDEN_SONIC_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new GoldenSonic(init),
});

registerDrawingType({
    type: 'goldensupersonic',
    group: 'geometry',
    label: msg('drawing.goldensupersonic.label', 'Golden Supersonic'),
    icon: GOLDEN_SUPERSONIC_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new GoldenSupersonic(init),
});

// ── patterns ──

registerDrawingType({
    type: 'xabcd',
    group: 'patterns',
    label: msg('drawing.xabcd.label', 'XABCD Pattern'),
    icon: XABCD_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new XABCD(init),
});

registerDrawingType({
    type: 'abcd',
    group: 'patterns',
    label: msg('drawing.abcd.label', 'ABCD Pattern'),
    icon: ABCD_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ABCDPattern(init),
});

registerDrawingType({
    type: 'elliottimpulse',
    group: 'patterns',
    label: msg('drawing.elliottimpulse.label', 'Elliott Impulse Wave (1-5)'),
    icon: ELLIOTT_IMPULSE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ElliottImpulse(init),
});

registerDrawingType({
    type: 'elliottcorrection',
    group: 'patterns',
    label: msg('drawing.elliottcorrection.label', 'Elliott Correction Wave (ABC)'),
    icon: ELLIOTT_CORRECTION_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ElliottCorrection(init),
});

registerDrawingType({
    type: 'headshoulders',
    group: 'patterns',
    label: msg('drawing.headshoulders.label', 'Head & Shoulders'),
    icon: HEAD_SHOULDERS_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new HeadShoulders(init),
});

// Named harmonics (XABCD with validated Fibonacci bands) — share an XABCD-shaped icon; the label names them.
const harmonic = { group: 'patterns' as const, icon: HARMONIC_ICON, defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' as const } };

registerDrawingType({ type: 'gartley', label: msg('drawing.gartley.label', 'Gartley'), ...harmonic, create: (init) => new Gartley(init) });
registerDrawingType({ type: 'bat', label: msg('drawing.bat.label', 'Bat'), ...harmonic, create: (init) => new Bat(init) });
registerDrawingType({ type: 'butterfly', label: msg('drawing.butterfly.label', 'Butterfly'), ...harmonic, create: (init) => new Butterfly(init) });
registerDrawingType({ type: 'crab', label: msg('drawing.crab.label', 'Crab'), ...harmonic, create: (init) => new Crab(init) });
registerDrawingType({ type: 'shark', label: msg('drawing.shark.label', 'Shark'), ...harmonic, create: (init) => new Shark(init) });
registerDrawingType({ type: 'cypher', label: msg('drawing.cypher.label', 'Cypher'), ...harmonic, create: (init) => new Cypher(init) });

// ── measurement ──

registerDrawingType({
    type: 'datepricerange',
    group: 'measure',
    label: msg('drawing.datepricerange.label', 'Date & Price Range'),
    icon: MEASURE_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new DatePriceRange(init),
});

// ── positions ──
// Shaded target zone above the entry edge, hollow stop zone below it.

registerDrawingType({
    type: 'position',
    group: 'measure',
    label: msg('drawing.position.longLabel', 'Long Position'),
    icon: POSITION_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new LongPosition(init),
});

registerDrawingType({
    type: 'shortposition',
    group: 'measure',
    label: msg('drawing.position.shortLabel', 'Short Position'),
    icon: SHORT_POSITION_ICON,
    defaultStyle: { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new ShortPosition(init),
});

// ── magnifier (lower-timeframe inset) ──

registerDrawingType({
    type: 'magnifier',
    group: 'measure',
    label: msg('drawing.magnifier.label', 'Magnifier'),
    icon: MAGNIFIER_ICON,
    // An empty border color means the THEME's contrast ink (white on dark, black on
    // light), resolved at paint time so it follows theme switches; a user pick wins.
    defaultStyle: { lineColor: '', lineWidth: 1, lineStyle: 'solid' },
    coversSeries: true, // the inset's backdrop must sit over the base candles it replaces
    placementHint: msg('drawing.magnifier.placementHint', 'Drag an area on the chart to view it at a lower timeframe'),
    create: (init) => new Magnifier(init),
});

// ── anchored VWAP ──

registerDrawingType({
    type: 'anchoredvwap',
    group: 'measure',
    label: msg('drawing.anchoredvwap.label', 'Anchored VWAP'),
    icon: VWAP_ICON,
    defaultStyle: { lineColor: INFO, lineWidth: 2, lineStyle: 'solid' },
    create: (init) => new AnchoredVwap(init),
});

// ── fixed-range volume profile ──

registerDrawingType({
    type: 'anchoredvolumeprofile',
    group: 'measure',
    label: msg('drawing.anchoredvolumeprofile.label', 'Anchored Volume Profile'),
    icon: AVP_ICON,
    defaultStyle: { lineColor: BULLISH, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new AnchoredVolumeProfile(init),
});


registerDrawingType({
    type: 'fixedrangevp',
    group: 'measure',
    label: msg('drawing.fixedrangevp.label', 'Fixed Range Volume Profile'),
    icon: FRVP_ICON,
    defaultStyle: { lineColor: BULLISH, lineWidth: 1, lineStyle: 'solid' },
    create: (init) => new FixedRangeVolumeProfile(init),
});

// ── price action ──

registerDrawingType({
    type: 'fairvaluegap',
    group: 'priceaction',
    label: msg('drawing.fairvaluegap.label', 'Fair Value Gap'),
    icon: FVG_ICON,
    defaultStyle: { lineColor: BULLISH, lineWidth: 1, lineStyle: 'solid' },
    placementHint: msg('drawing.fairvaluegap.placementHint', 'Click the middle candle of a gap'),
    create: (init) => new FairValueGap(init),
});

registerDrawingType({
    type: 'orderblock',
    group: 'priceaction',
    label: msg('drawing.orderblock.label', 'Order Block'),
    icon: ORDER_BLOCK_ICON,
    defaultStyle: { lineColor: BULLISH, lineWidth: 1, lineStyle: 'solid' },
    placementHint: msg('drawing.orderblock.placementHint', 'Click the candle that forms the block'),
    create: (init) => new OrderBlock(init),
});

registerDrawingType({
    type: 'liquidity',
    group: 'priceaction',
    label: msg('drawing.liquidity.label', 'Liquidity'),
    icon: LIQUIDITY_ICON,
    defaultStyle: { lineColor: WARNING, lineWidth: 1, lineStyle: 'solid' },
    placementHint: msg('drawing.liquidity.placementHint', "Click near a candle's high or low"),
    create: (init) => new Liquidity(init),
});
