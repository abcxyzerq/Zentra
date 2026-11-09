import { svg24 } from '../icons';

// Toolbar glyphs for the built-in drawing types: a miniature of each tool's geometry, drawn with
// the tier's stroke weight and a filled dot on every point the user
// places. Secondary geometry (guides, levels, bands) recedes through opacity.

const draw = (body: string): string => svg24(body);
/** An anchor: the filled dot where a tool takes a point. */
const dot = (x: number, y: number, r = 1.7): string => `<circle cx="${x}" cy="${y}" r="${r}" fill="currentColor" stroke="none"/>`;
const dots = (pts: ReadonlyArray<readonly [number, number]>, r = 1.5): string => pts.map(([x, y]) => dot(x, y, r)).join('');
const poly = (pts: ReadonlyArray<readonly [number, number]>, anchors = true): string =>
    `<polyline points="${pts.map((p) => p.join(' ')).join(' ')}"/>` + (anchors ? dots(pts, 1.4) : '');
const FILL = 'fill="currentColor" fill-opacity="0.14"';
const FAINT = 'opacity="0.5"';

/** A pitchfork: handle from the first anchor to the base, a bar across it, and three tines. */
const fork = (handle: string, base: number, half: number): string =>
    `${handle}<path d="M10 ${base - half}v${half * 2}"/>` +
    [-half, 0, half].map((d) => `<path d="M10 ${base + d}h11"/>`).join('');

// ── lines ──
export const LINE_ICON = draw(`<path d="M5 19 19 5"/>${dots([[5, 19], [19, 5]])}`);
export const HLINE_ICON = draw(`<path d="M3 12h18"/>${dot(12, 12)}`);
export const VLINE_ICON = draw(`<path d="M12 3v18"/>${dot(12, 12)}`);
export const RAY_ICON = draw(`<path d="M5 19 21 3"/>${dot(5, 19)}`);
export const HRAY_ICON = draw(`<path d="M4 12h17"/>${dot(4, 12)}`);
export const EXTLINE_ICON = draw(`<path d="M3 21 21 3"/>${dots([[8, 16], [16, 8]])}`);
export const CROSSLINE_ICON = draw(`<path d="M3 12h18M12 3v18"/>${dot(12, 12)}`);
export const INFOLINE_ICON = draw(`<path d="M5 19 19 5"/><rect x="11" y="13.5" width="9" height="5.5" rx="1.2"/>${dots([[5, 19], [19, 5]])}`);
export const TRENDANGLE_ICON = draw(`<path d="M4 19 20 7"/><path d="M4 19h16" ${FAINT}/><path d="M12 19A8 8 0 0 0 10.4 14.2"/>${dots([[4, 19], [20, 7]])}`);

// ── channels and forks ──
export const PARALLEL_ICON = draw(`<path d="M4 14 20 6v6L4 20Z" ${FILL} stroke="none"/><path d="M4 14 20 6M4 20 20 12"/>${dots([[4, 14], [20, 6], [12, 16]])}`);
export const DISJOINT_ICON = draw(`<path d="M4 7 20 10v4L4 18Z" ${FILL} stroke="none"/><path d="M4 7 20 10M4 18 20 14"/>${dots([[4, 7], [20, 14]])}`);
export const FLATTOP_ICON = draw(`<path d="M4 7h16v5L4 19Z" ${FILL} stroke="none"/><path d="M4 7h16M4 19 20 12"/>${dots([[4, 19], [20, 12]])}`);
export const REGRESSION_ICON = draw(`<path d="M4 12 20 4M4 20 20 12" ${FAINT}/><path d="M4 16 20 8" stroke-dasharray="3 2.5"/>${dots([[4, 16], [20, 8]])}`);
export const PITCHFORK_ICON = draw(fork('<path d="M4 12h6"/>' + dot(4, 12), 12, 6));
export const SCHIFF_ICON = draw(fork('<path d="M4 8l6 4"/>' + dot(4, 8), 12, 6));
export const MODSCHIFF_ICON = draw(fork('<path d="M6 9l4 3"/>' + dot(6, 9), 12, 6));
export const INSIDE_ICON = draw(fork('<path d="M4 12h6"/>', 12, 4));

// ── annotation ──
export const BOX_ICON = draw(`<rect x="4" y="6" width="16" height="12" rx="1.5" ${FILL}/>${dots([[4, 6], [20, 18]])}`);
export const TEXT_ICON = draw('<path d="M6 6h12M12 6v13M9.5 19h5"/>');
export const CALLOUT_ICON = draw(`<rect x="3" y="4" width="18" height="9.5" rx="2"/><path d="M7.5 8.8h9"/><path d="M8.5 13.5 6.2 18.6"/>${dot(5.6, 20)}`);
export const NOTE_ICON = draw('<path d="M5 4h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-7l-4 4v-4H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z"/><path d="M8 8.5h8M8 12h5"/>');
export const PRICE_NOTE_ICON = draw(`<rect x="10" y="4.5" width="11" height="8" rx="1.5"/><path d="M10 9 5.5 15.5"/>${dot(4.8, 16.6)}`);
export const COMMENT_ICON = draw('<path d="M12 4c4.4 0 8 2.9 8 6.5S16.4 17 12 17c-.8 0-1.6-.1-2.3-.3L5.5 19.5l1-3.6C4.9 14.8 4 12.8 4 10.5 4 6.9 7.6 4 12 4Z"/>');
export const PRICE_LABEL_ICON = draw('<path d="M3 12 7 8h12a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H7Z"/><path d="M11 12h6"/>');
export const SIGNPOST_ICON = draw(`<path d="M12 11.5V21"/><rect x="5" y="4" width="14" height="7.5" rx="1.2"/><path d="M9 7.75h6"/>${dot(12, 20.5, 1.4)}`);

// ── shapes and brushes ──
export const ARROW_ICON = draw(`<path d="M5.5 18.5 18 6M11 6h7v7"/>${dot(5.5, 18.5)}`);
export const ELLIPSE_ICON = draw(`<ellipse cx="12" cy="12" rx="9" ry="6" ${FILL}/>${dots([[3, 12], [21, 12]])}`);
export const TRIANGLE_ICON = draw(`<path d="M12 4 20 19H4Z" ${FILL}/>${dots([[12, 4], [20, 19], [4, 19]])}`);
export const POLYLINE_ICON = draw(poly([[3, 17], [9, 10], [13, 14], [21, 5]]));
export const FREEHAND_ICON = draw('<path d="M9.5 12 17 4.5a2.12 2.12 0 0 1 3 3L12.5 15"/><path d="M7 14a3 3 0 0 0-3 3c0 1.3-1.2 1.5-1.5 2 .8.9 2 1.5 3.5 1.5a3.5 3.5 0 0 0 3.5-3.5 3 3 0 0 0-2.5-3Z"/>');
export const HIGHLIGHTER_ICON = draw('<path d="M9 11 15 5l4 4-6 6H9Z"/><path d="M9 15l-2 2"/><path d="M4 21h6"/>');
export const CIRCLE_ICON = draw(`<circle cx="12" cy="12" r="8" ${FILL}/>${dots([[12, 12], [20, 12]])}`);
export const ROTRECT_ICON = draw(`<path d="M3.9 12 16.1 5l4 7-12.2 7Z" ${FILL}/>${dots([[3.9, 12], [16.1, 5], [7.9, 19]])}`);
export const PATH_ICON = draw(`<path d="M4 19 9 11l4 3 4-6 3-4"/><path d="M16.8 4.6 20 4l-.6 3.2"/>${dots([[4, 19], [9, 11], [13, 14], [17, 8]], 1.4)}`);
export const ARC_ICON = draw(`<path d="M4 17a8 8 0 0 1 16 0"/><path d="M4 17h16" ${FAINT}/>${dots([[4, 17], [20, 17], [12, 9]])}`);
export const CURVE_ICON = draw(`<path d="M4 18Q12 1 20 14"/>${dots([[4, 18], [20, 14], [12, 8.5]])}`);
export const ARROW_UP_ICON = draw('<path d="M12 20V5"/><path d="M6.5 10.5 12 5l5.5 5.5"/>');
export const ARROW_DOWN_ICON = draw('<path d="M12 4v15"/><path d="M6.5 13.5 12 19l5.5-5.5"/>');
export const FLAG_MARK_ICON = draw('<path d="M6 21V4"/><path d="M6 5h11l-2.5 3.5L17 12H6" fill="currentColor" stroke="none"/>');
export const ICON_STAMP_ICON = draw('<path d="m12 3 2.6 5.8 6.4.6-4.8 4.2 1.4 6.2L12 16.9 6.4 19.8 7.8 13.6 3 9.4l6.4-.6Z"/>');

// ── fibonacci ──
const levels = (ys: number[], x1 = 3, x2 = 21): string => `<path d="${ys.map((y) => `M${x1} ${y}H${x2}`).join('')}" ${FAINT}/>`;
export const FIB_RETRACE_ICON = draw(`${levels([5, 10, 14, 19])}<path d="M6 19 18 5"/>${dots([[6, 19], [18, 5]])}`);
export const FIB_EXTEND_ICON = draw(`${levels([8, 12.5, 17, 21], 9)}<path d="M4 18 9 8"/>${dots([[4, 18], [9, 8]])}`);
export const FIB_TREND_ICON = draw(`${levels([4, 9, 14], 12)}${poly([[3, 19], [8, 8], [12, 14]])}`);
export const FIB_FAN_ICON = draw(`<path d="M4 20 20 5M4 20 21 11M4 20 21 17M4 20h16"/>${dots([[4, 20], [20, 5]])}`);
export const FIB_TZ_ICON = draw(`<path d="M8 4v16M11 4v16M15 4v16M21 4v16" ${FAINT}/><path d="M4 4v16"/>${dot(4, 12)}`);
export const FIB_CHANNEL_ICON = draw(`<path d="M3 12 21 3M3 20l18-9" ${FAINT}/><path d="M3 16 21 7"/>${dots([[3, 16], [21, 7]])}`);
export const FIB_SPEEDFAN_ICON = draw(`<path d="M4 4h16v16H4Z" ${FAINT}/><path d="M4 4 20 20M4 4l16 8M4 4l8 16"/>${dot(4, 4)}`);
export const FIB_TRENDTIME_ICON = draw(`<path d="M13 4v16M16 4v16M21 4v16" ${FAINT}/><path d="M3 19 9 9"/>${dots([[3, 19], [9, 9]])}`);
export const FIB_CIRCLES_ICON = draw(`<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6" ${FAINT}/>${dot(12, 12)}`);
export const FIB_ARCS_ICON = draw(`<path d="M8.5 20a3.5 3.5 0 0 1 7 0M5.25 20a6.75 6.75 0 0 1 13.5 0M2 20a10 10 0 0 1 20 0"/>${dot(12, 20, 1.5)}`);
export const FIB_WEDGE_ICON = draw(`<path d="M4 20 20 16M4 20 14 4"/><path d="M11.8 18.1A8 8 0 0 0 8.2 13.2M16.6 16.9A13 13 0 0 0 10.9 9" ${FAINT}/>${dot(4, 20)}`);
export const FIB_SPIRAL_ICON = draw('<path d="M13 12a2 2 0 1 1-2-2 4 4 0 0 1 4 4 6 6 0 0 1-9 5.2 9 9 0 0 1 .5-15"/>');

// ── gann ──
export const GANN_FAN_ICON = draw(`<path d="M4 20h16M4 20l16-7M4 20 20 6M4 20 15 4M4 20 9 4M4 20V4"/>${dot(4, 20)}`);
export const GANN_BOX_ICON = draw(`<rect x="4" y="4" width="16" height="16" rx="1" ${FILL}/><path d="M4 12h16M12 4v16" ${FAINT}/><path d="M4 4 20 20"/>${dots([[4, 4], [20, 20]])}`);
export const GANN_SQUARE_ICON = draw(`<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M4 20 20 4M4 20l16-8M4 20 12 4" ${FAINT}/><path d="M4 20a16 16 0 0 1 16-16" opacity="0.35"/>${dot(4, 20)}`);

// ── cycles and waves ──
export const DEDEKIND_ICON = draw(
    '<path d="M2 20h20"/><path d="M4 20a8 8 0 0 1 16 0" opacity="0.9"/>' +
        '<path d="M6 20a4 4 0 0 1 8 0" opacity="0.75"/><path d="M10 20a2 2 0 0 1 4 0" opacity="0.6"/>' +
        '<path d="M8 20v-6M12 20v-9M16 20v-6" opacity="0.45"/>',
);
export const SONIC_ICON = draw(
    '<circle cx="16" cy="12" r="5" opacity="0.55"/><circle cx="13" cy="12" r="3.5" opacity="0.75"/><circle cx="10.5" cy="12" r="2"/>' +
        '<path d="M8 4v16"/>',
);
export const SUPERSONIC_ICON = draw(
    '<circle cx="17" cy="12" r="4.5" opacity="0.45"/><circle cx="13" cy="12" r="3" opacity="0.7"/><circle cx="10" cy="12" r="1.6"/>' +
        '<path d="M6 12 16 5M6 12 16 19"/>',
);
export const GOLDEN_SONIC_ICON = draw(
    '<circle cx="16" cy="12" r="5" opacity="0.4"/><circle cx="13" cy="12" r="3.2" opacity="0.65"/><circle cx="10.8" cy="12" r="1.8"/>' +
        '<path d="M8 4v16"/><path d="M15 8.5h2M12.5 10h2" opacity="0.5"/>',
);
export const GOLDEN_SUPERSONIC_ICON = draw(
    '<circle cx="17" cy="12" r="4.5" opacity="0.4"/><circle cx="12.5" cy="12" r="2.8" opacity="0.65"/><circle cx="9.8" cy="12" r="1.4"/>' +
        '<path d="M6 12 16 5M6 12 16 19"/>',
);

// ── patterns ──
export const XABCD_ICON = draw(`<path d="M3 18 11 14 20 16" ${FAINT} stroke-dasharray="2.5 2.5"/>${poly([[3, 18], [7, 8], [11, 14], [15, 6], [20, 16]])}`);
export const ABCD_ICON = draw(`<path d="M4 17 14 15M9 7 20 5" ${FAINT} stroke-dasharray="2.5 2.5"/>${poly([[4, 17], [9, 7], [14, 15], [20, 5]])}`);
export const ELLIOTT_IMPULSE_ICON = draw(poly([[3, 19], [7, 10], [10, 14], [15, 4], [18, 11], [21, 3]]));
export const ELLIOTT_CORRECTION_ICON = draw(poly([[3, 6], [8, 15], [14, 10], [21, 19]]));
export const HEAD_SHOULDERS_ICON = draw(`<path d="M3 18 6 12 9 16 12 5 15 16 18 12 21 18"/>${dots([[6, 12], [12, 5], [18, 12]], 1.4)}`);
export const HARMONIC_ICON = draw('<path d="M3 17 7 6 12 14 17 5 21 16"/><path d="M3 17 21 16" opacity="0.45"/>');

// ── measure, positions, volume ──
export const MEASURE_ICON = draw(`<rect x="4" y="6" width="16" height="12" rx="1.5" ${FILL}/><path d="M4 18 20 6" ${FAINT}/>${dots([[4, 18], [20, 6]])}`);
/** A position tool: an entry rail and a stop rail, each opened by a hollow anchor, around the side's letter. */
const position = (letter: string): string =>
    draw(
        '<circle cx="5" cy="5.5" r="1.8"/><path d="M7 5.5h14"/>' +
            '<circle cx="5" cy="18.5" r="1.8"/><path d="M7 18.5h14"/>' +
            letter,
    );
export const POSITION_ICON = position('<path d="M10 8.5v7h5"/>');
export const SHORT_POSITION_ICON = position(
    '<path d="M15 9.4C14.5 8.7 13.7 8.3 12.7 8.3c-1.5 0-2.5.8-2.5 1.9 0 2.5 5.1 1.2 5.1 3.7 0 1.2-1.1 2-2.7 2-1.1 0-2.1-.4-2.7-1.2"/>',
);
export const MAGNIFIER_ICON = draw('<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.3 15.3 5.2 5.2"/><path d="M8 12.5v-3M10.5 13.5v-5.5M13 12v-2"/>');
export const VWAP_ICON = draw(`<path d="M5 3v18" ${FAINT}/><path d="M5 16c4 0 5-9 8-9s3 5 8 3"/>${dot(5, 16)}`);
export const AVP_ICON = draw(`<path d="M20 3v18" ${FAINT}/><path d="M4 6h9M4 10h13M4 14h7M4 18h11"/>${dot(20, 12)}`);
export const FRVP_ICON = draw(`<path d="M4 4v16" ${FAINT}/><path d="M4 8h10M4 12h14M4 16h8"/>${dots([[4, 4], [4, 20]])}`);
export const FVG_ICON = draw('<path d="M6 15v6M12 3v18M18 2v6"/><rect x="3.5" y="9.5" width="17" height="5" rx="1" fill="currentColor" fill-opacity="0.28" stroke-width="1.4"/>');
export const ORDER_BLOCK_ICON = draw('<rect x="4" y="7.5" width="5" height="8" rx="1"/><path d="M6.5 4v3.5M6.5 15.5V19"/><rect x="9" y="7.5" width="11.5" height="8" rx="1" fill="currentColor" fill-opacity="0.22" stroke-width="1.4"/>');
export const LIQUIDITY_ICON = draw('<path d="M3 8h12" stroke-dasharray="2.5 2.5"/><path d="m16.5 4.5 4 4m0-4-4 4"/><path d="M3.5 20 8 13.5l4 3.5 5-8"/>');
