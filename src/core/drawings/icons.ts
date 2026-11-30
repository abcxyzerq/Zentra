import { svg24 } from '../icons';

// Toolbar glyphs for the built-in drawing types: a miniature of each tool's geometry, drawn with
// the tier's stroke weight and a hollow ring on every point the user places. A line stops at a
// ring's edge instead of crossing it, so the anchor stays open at any size. Every stroke has the
// same ink: a dotted line marks what a tool extends past its anchors, or a secondary guide, and a
// small tag at a line's end marks the axis label a horizontal or vertical line carries.

type P = readonly [number, number];

const draw = (body: string): string => svg24(body);
/** Ring radius, and how far a line pulls back from an anchor to stop at the ring's edge. */
const R = 2;
const n = (v: number): number => +v.toFixed(2);
const line = (d: string, attrs = ''): string => `<path d="${d}"${attrs ? ' ' + attrs : ''}/>`;
/** An anchor: the hollow ring where a tool takes a point. */
const ring = ([x, y]: P): string => `<circle cx="${x}" cy="${y}" r="${R}"/>`;
const rings = (...pts: P[]): string => pts.map(ring).join('');
/** Path data for the segment a→b, pulled back `ta`/`tb` from its ends: `R` stops at a ring, 0 reaches the point. */
const seg = (a: P, b: P, ta = R, tb = R): string => {
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const ux = (b[0] - a[0]) / l;
    const uy = (b[1] - a[1]) / l;
    return `M${n(a[0] + ux * ta)} ${n(a[1] + uy * ta)}L${n(b[0] - ux * tb)} ${n(b[1] - uy * tb)}`;
};
/** Ringed anchors joined in order; `closed` joins the last back to the first. */
const chain = (pts: P[], closed = false): string => {
    const ends = closed ? [...pts, pts[0]!] : pts;
    return line(ends.slice(1).map((p, i) => seg(ends[i]!, p)).join('')) + rings(...pts);
};
/** A polyline ringed only at its two ends. */
const zigzag = (pts: P[]): string =>
    line(pts.slice(1).map((p, i) => seg(pts[i]!, p, i === 0 ? R : 0, i === pts.length - 2 ? R : 0)).join('')) + rings(pts[0]!, pts[pts.length - 1]!);
/** Path data for an arc of the ellipse at (cx, cy), from angle a0 to a1 in degrees, clockwise on screen (0 = right, 90 = down). */
const arc = (cx: number, cy: number, rx: number, ry: number, a0: number, a1: number): string => {
    const at = (a: number): string => `${n(cx + rx * Math.cos((a * Math.PI) / 180))} ${n(cy + ry * Math.sin((a * Math.PI) / 180))}`;
    return `M${at(a0)}A${rx} ${ry} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${at(a1)}`;
};
/** The angle a ring covers on a curve of radius r, in degrees: how far an arc stops short of an anchor on it. */
const gap = (r: number): number => (2 * Math.asin(R / (2 * r)) * 180) / Math.PI;
/** Where a ray from p along (dx, dy) leaves the glyph's 2.5–21.5 box. */
const exit = (p: P, dx: number, dy: number): P => {
    const tx = dx > 0 ? (21.5 - p[0]) / dx : dx < 0 ? (2.5 - p[0]) / dx : Infinity;
    const ty = dy > 0 ? (21.5 - p[1]) / dy : dy < 0 ? (2.5 - p[1]) / dy : Infinity;
    const t = Math.min(tx, ty);
    return [p[0] + dx * t, p[1] + dy * t];
};
/** A dotted line from a to b, a dot landing on each end: the extension past an anchor, or a guide. */
const dotted = (a: P, b: P): string => {
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const step = l / Math.max(1, Math.round(l / 3));
    // Overshoot by a hair so rounding never drops the last dot.
    const ex = n(b[0] + ((b[0] - a[0]) / l) * 0.05);
    const ey = n(b[1] + ((b[1] - a[1]) / l) * 0.05);
    return `<path d="M${n(a[0])} ${n(a[1])}L${ex} ${ey}" stroke-dasharray="0 ${n(step)}"/>`;
};
/** The point `d` along a→b from a. */
const along = (a: P, b: P, d: number): P => {
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
    return [a[0] + ((b[0] - a[0]) / l) * d, a[1] + ((b[1] - a[1]) / l) * d];
};
/** Dots along any path data (an arc, a curve): even spacing, no end alignment. */
const DOTS = 'stroke-dasharray="0 3"';
/** A square frame whose bottom-left and top-right corners are anchors. */
const FRAME = 'M4.5 17.5v-13h13M19.5 6.5v13h-13';
const BL: P = [4.5, 19.5];
const TR: P = [19.5, 4.5];

/** A pitchfork: a median from `o` through the middle of the b–c bar, and a tine from each end of the bar. */
const fork = (o: P, b: P, c: P, oTrim = R): string => {
    const m: P = [(b[0] + c[0]) / 2, (b[1] + c[1]) / 2];
    const dx = m[0] - o[0];
    const dy = m[1] - o[1];
    return line(seg(o, exit(m, dx, dy), oTrim, 0) + seg(b, c) + seg(b, exit(b, dx, dy), R, 0) + seg(c, exit(c, dx, dy), R, 0)) + rings(b, c);
};

// ── lines ──
export const LINE_ICON = draw(chain([BL, TR]));
// A horizontal line runs across the chart and labels its price on the axis: the tag at its end.
export const HLINE_ICON = draw(line('M2.5 12h4M10.5 12h5') + '<path d="M15.5 12l2-2.5h4v5h-4Z"/>' + ring([8.5, 12]));
// A vertical line labels its time on the axis below.
export const VLINE_ICON = draw(line('M12 2.5v4M12 10.5v5') + '<path d="M12 15.5l-2.5 2v4h5v-4Z"/>' + ring([12, 8.5]));
const RAY_B: P = [11.5, 12.5];
export const RAY_ICON = draw(line(seg(BL, RAY_B)) + dotted(along(RAY_B, [21.5, 2.5], 3.75), [21.5, 2.5]) + rings(BL, RAY_B));
export const HRAY_ICON = draw(line('M6.5 12h6') + dotted([15.5, 12], [21.5, 12]) + ring([4.5, 12]));
const EXT_A: P = [8.5, 15.5];
const EXT_B: P = [15.5, 8.5];
export const EXTLINE_ICON = draw(
    line(seg(EXT_A, EXT_B)) + dotted(along(EXT_A, [2.5, 21.5], 3.75), [2.5, 21.5]) + dotted(along(EXT_B, [21.5, 2.5], 3.75), [21.5, 2.5]) + rings(EXT_A, EXT_B),
);
export const CROSSLINE_ICON = draw(line('M2.5 12H10M14 12h7.5M12 2.5V10M12 14v7.5') + ring([12, 12]));
export const INFOLINE_ICON = draw(chain([BL, TR]) + '<rect x="12.5" y="15" width="9" height="6" rx="1.5"/>');
export const TRENDANGLE_ICON = draw(line(seg(BL, [19.5, 6]) + 'M6.5 19.5h14' + arc(4.5, 19.5, 8.5, 8.5, 318, 360)) + rings(BL, [19.5, 6]));

// ── channels and forks ──
export const PARALLEL_ICON = draw(chain([[4.5, 13.5], [19.5, 6]]) + line(seg([3.5, 20.5], [12, 16.25], 0) + seg([12, 16.25], [20.5, 12], R, 0)) + ring([12, 16.25]));
export const DISJOINT_ICON = draw(chain([[4.5, 5], [19.5, 9.5]]) + chain([[4.5, 19], [19.5, 14.5]]));
export const FLATTOP_ICON = draw(chain([[4.5, 11], [19.5, 5]]) + chain([[4.5, 19], [19.5, 19]]));
export const REGRESSION_ICON = draw(dotted([4.5, 10], [19.5, 3]) + dotted([4.5, 21], [19.5, 14]) + chain([[4.5, 15.5], [19.5, 8.5]]));
export const PITCHFORK_ICON = draw(fork(BL, [7, 10], [14, 17]) + ring(BL));
export const SCHIFF_ICON = draw(chain([[3.25, 19], [11.75, 19]]) + fork([7.5, 19], [11, 8.5], [18, 15.5], 0));
export const MODSCHIFF_ICON = draw(chain([[3.5, 16], [11, 20.5]]) + fork([7.25, 18.25], [10.75, 7.75], [17.75, 14.75], 0));
export const INSIDE_ICON = draw(
    line(
        seg([4.5, 20.5], [8, 9.5]) + seg([8, 9.5], [14, 15.5]) + seg([6.25, 15], exit([11, 12.5], 4.75, -2.5), 0, 0) +
            seg([8, 9.5], exit([8, 9.5], 4.75, -2.5), R, 0) + seg([14, 15.5], exit([14, 15.5], 4.75, -2.5), R, 0),
    ) + rings([4.5, 20.5], [8, 9.5], [14, 15.5]),
);

// ── annotation ──
export const BOX_ICON = draw(line('M3.5 15.5v-9h15M20.5 8.5v9h-15') + rings([3.5, 17.5], [20.5, 6.5]));
export const TEXT_ICON = draw('<path d="M5.5 7V5h13v2M12 5v14M9.5 19h5"/>');
export const CALLOUT_ICON = draw(
    '<path d="M7 14H5a1.5 1.5 0 0 1-1.5-1.5v-7A1.5 1.5 0 0 1 5 4h14a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 19 14h-7.5"/>' +
        line(seg(BL, [7, 14], R, 0) + seg(BL, [11.5, 14], R, 0)) + ring(BL),
);
export const NOTE_ICON = draw('<rect x="4.5" y="3.5" width="15" height="11" rx="1.5"/><path d="M8 7.5h8M8 10.5h5M12 14.5v3"/>' + ring([12, 19.5]));
export const PRICE_NOTE_ICON = draw('<rect x="9.5" y="3.5" width="12" height="8.5" rx="1.5"/><path d="M13 7.75h5"/>' + line(seg(BL, [10.5, 12], R, 0)) + ring(BL));
export const COMMENT_ICON = draw('<path d="M4 19.5V12a7.5 7.5 0 0 1 7.5-7.5h1a7.5 7.5 0 0 1 0 15Z"/>');
export const PRICE_LABEL_ICON = draw('<path d="M6.2 10.9 10 7.5h9.5a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H10l-3.8-3.4"/>' + ring([4.5, 12]));
export const SIGNPOST_ICON = draw('<circle cx="12" cy="9.5" r="6.5"/><path d="M9.5 8h5M9.5 11h3M12 16v5.5"/>');

// ── shapes and brushes ──
export const ARROW_ICON = draw(line(seg(BL, TR, R, 0) + 'M12.5 4.5h7v7') + ring(BL));
export const ELLIPSE_ICON = draw(
    line(arc(12, 12, 7.5, 5.5, 201, 254.7) + arc(12, 12, 7.5, 5.5, 285.3, 339) + arc(12, 12, 7.5, 5.5, 21, 74.7) + arc(12, 12, 7.5, 5.5, 105.3, 159)) +
        rings([4.5, 12], [12, 6.5], [19.5, 12], [12, 17.5]),
);
export const TRIANGLE_ICON = draw(chain([[7, 4.5], [19.5, 19], [4.5, 19]], true));
export const POLYLINE_ICON = draw(chain([[4.5, 19], [4.5, 10.5], [11.5, 4.5], [19.5, 9], [14, 17]]));
// A round brush: the handle, its ferrule, and bristles that swell and taper to a point, mirrored
// about the brush's axis (x + y = 24); the inner stroke is the bristles' sweep.
export const FREEHAND_ICON = draw(
    '<path d="M20.5 3.5l-4 4"/><path d="M15.37 6.37l2.26 2.26-2.5 2.5-2.26-2.26Z"/>' +
        '<path d="M12.87 8.87C9.2 9.2 8.5 13 5 19c6-3.5 9.8-3.7 10.13-7.87"/><path d="M12.3 12.3c-1.4 2-2.8 3.6-4.6 4.9"/>',
);
export const HIGHLIGHTER_ICON = draw('<path d="M9 11 15 5l4 4-6 6H9Z"/><path d="M9 15l-2 2"/><path d="M4 21h6"/>');
export const CIRCLE_ICON = draw(line(arc(11, 12, 8, 8, gap(8), 360 - gap(8))) + rings([11, 12], [19, 12]));
export const ROTRECT_ICON = draw(chain([[4.5, 13], [13.5, 5], [19.1, 11.3], [10.1, 19.3]], true));
export const PATH_ICON = draw(
    line(seg([4.5, 18.5], [10, 10]) + seg([10, 10], [14, 14.5], R, 0) + seg([14, 14.5], [20.5, 4.5], 0, 0) + 'M15.5 4.5h5v5') + rings([4.5, 18.5], [10, 10]),
);
// The arc is the circle through its three anchors: center (12, 14.93), radius 7.93.
export const ARC_ICON = draw(
    line(
        seg([4.5, 17.5], [19.5, 17.5]) +
            arc(12, 14.93, 7.93, 7.93, 161.1 + gap(7.93), 270 - gap(7.93)) +
            arc(12, 14.93, 7.93, 7.93, 270 + gap(7.93), 378.9 - gap(7.93)),
    ) + rings([4.5, 17.5], [19.5, 17.5], [12, 7]),
);
export const CURVE_ICON = draw('<path d="M5.3 17.2Q11 1 18.5 12.3"/>' + rings([4.5, 19], [19.5, 14]));
export const ARROW_UP_ICON = draw('<path d="M12 3.5 19.5 11.5H15v9H9v-9H4.5Z"/>');
export const ARROW_DOWN_ICON = draw('<path d="M12 20.5 4.5 12.5H9v-9h6v9h4.5Z"/>');
export const FLAG_MARK_ICON = draw('<path d="M5.5 21V3.5M5.5 4.5h13l-3 4 3 4h-13"/>');
export const ICON_STAMP_ICON = draw('<path d="m12 3 2.6 5.8 6.4.6-4.8 4.2 1.4 6.2L12 16.9 6.4 19.8 7.8 13.6 3 9.4l6.4-.6Z"/>');

// ── fibonacci ──
export const FIB_RETRACE_ICON = draw(line('M3 5h14.5M3 9.7h18M3 14.3h18M6.5 19H21') + rings([19.5, 5], [4.5, 19]));
export const FIB_EXTEND_ICON = draw(line(seg(BL, [10.5, 9.5]) + 'M8 4.5h13M12.5 9.5H21M11 14.5h10M6.5 19.5H21') + rings(BL, [10.5, 9.5]));
export const FIB_TREND_ICON = draw(
    line(seg([4.5, 8.5], [15, 4.5]) + seg([15, 4.5], [4.5, 14.5]) + 'M6.5 14.5H21M3 18h18M3 21.5h18') + rings([4.5, 8.5], [15, 4.5], [4.5, 14.5]),
);
export const FIB_FAN_ICON = draw(line(seg(BL, [19.5, 5]) + seg(BL, [21.5, 10.5], R, 0) + seg(BL, [21.5, 16], R, 0)) + rings(BL, [19.5, 5]));
export const FIB_TZ_ICON = draw(line('M4.5 2.5v2M4.5 8.5v13M9 2.5V13M9 17v4.5M14.5 2.5v19M21 2.5v19' + seg([4.5, 6.5], [9, 15])) + rings([4.5, 6.5], [9, 15]));
export const FIB_CHANNEL_ICON = draw(chain([[4.5, 10], [19.5, 4]]) + line(seg([4.5, 15.5], [21.5, 8.7], R, 0) + 'M4 21.2 21.5 14.2') + ring([4.5, 15.5]));
export const FIB_SPEEDFAN_ICON = draw(line('M4.5 17.5v-15M6.5 19.5h15' + seg(BL, TR) + seg(BL, [21, 12.5], R, 0) + seg(BL, [11.5, 3], R, 0)) + rings(BL, TR));
export const FIB_TRENDTIME_ICON = draw(chain([[4.5, 5.5], [7, 19.5], [13, 19.5]]) + line('M13 2.5v15M17.5 2.5v19M21.5 2.5v19'));
export const FIB_CIRCLES_ICON = draw(
    '<circle cx="12" cy="12" r="5.5"/>' + line(arc(12, 12, 9.5, 9.5, 135 + gap(9.5), 495 - gap(9.5))) + rings([12, 12], [5.28, 18.72]),
);
export const FIB_ARCS_ICON = draw(
    line(arc(12, 6.5, 5.5, 5.5, 0, 180) + arc(12, 6.5, 9.5, 9.5, 0, 90 - gap(9.5)) + arc(12, 6.5, 9.5, 9.5, 90 + gap(9.5), 180)) + rings([12, 6.5], [12, 16]),
);
export const FIB_WEDGE_ICON = draw(
    line(seg(BL, [4.5, 4.5]) + seg(BL, [19.5, 19.5]) + arc(4.5, 19.5, 7.5, 7.5, 270, 360) + arc(4.5, 19.5, 11.5, 11.5, 270, 360)) +
        rings(BL, [4.5, 4.5], [19.5, 19.5]),
);
export const FIB_SPIRAL_ICON = draw('<path d="M11 14a4 4 0 0 0 4-4 6 6 0 0 0-9-5.2 9 9 0 0 0 .5 15"/>' + line(seg([11, 12], TR)) + rings([11, 12], TR));

// ── gann ──
export const GANN_FAN_ICON = draw(
    line(
        seg(BL, [12.5, 11.5]) + seg([12.5, 11.5], [21, 3], R, 0) + seg(BL, [21.5, 12.5], R, 0) + seg(BL, [21.5, 17], R, 0) +
            seg(BL, [11.5, 2.5], R, 0) + seg(BL, [7, 2.5], R, 0),
    ) + rings(BL, [12.5, 11.5]),
);
export const GANN_BOX_ICON = draw(line('M4.5 4.5v13M9.5 4.5v15M14.5 4.5v15M19.5 6.5v13M4.5 4.5h13M4.5 9.5h15M4.5 14.5h15M6.5 19.5h13') + rings(BL, TR));
export const GANN_SQUARE_ICON = draw(
    line(FRAME + seg(BL, TR) + seg(BL, [19.5, 12], R, 0) + seg(BL, [12, 4.5], R, 0)) + line(arc(4.5, 19.5, 10, 10, 270, 360), DOTS) + rings(BL, TR),
);

// ── cycles and waves ──
export const DEDEKIND_ICON = draw(
    '<path d="M2.5 20h19"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/><path d="M8 20a4 4 0 0 1 8 0"/>' + dotted([12, 17.5], [12, 6.5]),
);
// The sonic tools: arcs widening from the anchor line; the super variants open between two rays,
// and the golden ones add their ratio guide.
export const SONIC_ICON = draw('<path d="M7.5 3.5v6.5M7.5 14v6.5"/><path d="M10.5 8a4 4 0 0 1 0 8"/><path d="M13 5a7 7 0 0 1 0 14"/>' + ring([7.5, 12]));
export const SUPERSONIC_ICON = draw(
    line('M7.7 11 18.5 4.5M7.7 13l10.8 6.5') + '<path d="M12.5 9.4a3 3 0 0 1 0 5.2"/><path d="M16 7.3a7 7 0 0 1 0 9.4"/>' + ring([6, 12]),
);
export const GOLDEN_SONIC_ICON = draw(
    '<path d="M7.5 3.5v6.5M7.5 14v6.5"/><path d="M10.5 8a4 4 0 0 1 0 8"/><path d="M13 5a7 7 0 0 1 0 14"/>' + dotted([10, 12], [21.5, 12]) + ring([7.5, 12]),
);
export const GOLDEN_SUPERSONIC_ICON = draw(
    line('M7.7 11 18.5 4.5M7.7 13l10.8 6.5') + '<path d="M12.5 9.4a3 3 0 0 1 0 5.2"/><path d="M16 7.3a7 7 0 0 1 0 9.4"/>' + dotted([9, 12], [21.5, 12]) + ring([6, 12]),
);

// ── patterns ──
export const XABCD_ICON = draw(chain([[3.5, 18.5], [8, 6.5], [12, 14.5], [16, 6.5], [20.5, 18.5]]) + line(seg([3.5, 18.5], [12, 14.5]) + seg([12, 14.5], [20.5, 18.5])));
export const ABCD_ICON = draw(
    dotted(along([4.5, 18.5], [14.5, 16], 3.5), along([14.5, 16], [4.5, 18.5], 3.5)) +
        dotted(along([9.5, 6], [19.5, 4.5], 3.5), along([19.5, 4.5], [9.5, 6], 3.5)) +
        chain([[4.5, 18.5], [9.5, 6], [14.5, 16], [19.5, 4.5]]),
);
export const ELLIOTT_IMPULSE_ICON = draw(zigzag([[3.5, 19.5], [7.5, 11], [10.5, 15], [14.5, 6], [17.5, 10.5], [20.5, 4.5]]));
export const ELLIOTT_CORRECTION_ICON = draw(zigzag([[4.5, 5.5], [9.5, 15.5], [14.5, 9.5], [19.5, 18.5]]));
export const HEAD_SHOULDERS_ICON = draw(
    dotted([2.5, 16.5], [21.5, 16.5]) +
        line(
            'M2.5 19 6.5 11.5l3 5' + seg([9.5, 16.5], [12, 4.5], 0) + seg([12, 4.5], [14.5, 16.5], R, 0) + 'M14.5 16.5l3-5 4 7.5',
        ) +
        ring([12, 4.5]),
);
// Two triangles meeting at the middle anchor: the shape every named harmonic shares.
export const HARMONIC_ICON = draw(
    line(
        seg([3.5, 18], [8, 5.5], R, 0) + seg([8, 5.5], [12, 13], 0) + seg([12, 13], [16, 5.5], R, 0) + seg([16, 5.5], [20.5, 18], 0) +
            seg([3.5, 18], [12, 13]) + seg([12, 13], [20.5, 18]),
    ) + rings([3.5, 18], [12, 13], [20.5, 18]),
);

// ── measure, positions, volume ──
export const MEASURE_ICON = draw(line(FRAME + 'M12 16V8M9.5 10.5 12 8l2.5 2.5M8 12h8M13.5 9.5 16 12l-2.5 2.5') + rings(BL, TR));
// A position tool: three price rails, the outer two ringed where they are dragged. The entry rail
// splits them into the target (the wider zone, lettered with the side) and the stop. Long aims up,
// short down.
export const POSITION_ICON = draw(line('M6.5 4.5h15M2.5 15.5h19M6.5 19.5h15M11.5 7.5v5h3.5') + rings([4.5, 4.5], [4.5, 19.5]));
export const SHORT_POSITION_ICON = draw(
    line('M6.5 4.5h15M2.5 8.5h19M6.5 19.5h15M15 11.5h-2.75a1.25 1.25 0 0 0 0 2.5h1.5a1.25 1.25 0 0 1 0 2.5H11') + rings([4.5, 4.5], [4.5, 19.5]),
);
export const MAGNIFIER_ICON = draw('<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.3 15.3 5.2 5.2"/><path d="M8 12.5v-3M10.5 13.5v-5.5M13 12v-2"/>');
export const VWAP_ICON = draw(dotted([4.5, 2.5], [4.5, 12]) + '<path d="M6.4 14.9c3.6-.9 4.6-7.9 7.6-7.9s3 5 7.5 3.5"/>' + ring([4.5, 15.5]));
// The volume profiles: rows of volume standing clear of the anchor lines they hang from, the
// longest one the point of control. The anchored profile has one anchor line, the fixed range two.
export const AVP_ICON = draw(line('M5 17.5v-15M9 5h5M9 8.5h11.5M9 12h8.5M9 15.5h4.5') + ring([5, 19.5]));
export const FRVP_ICON = draw(line('M4.5 17.5v-15M19.5 6.5v15M8 6.5h4M8 10h8M8 13.5h5.5M8 17h3') + rings(BL, TR));
export const FVG_ICON = draw('<path d="M6 15v6M12 3v18M18 2v6"/><rect x="3.5" y="9.5" width="17" height="5" rx="1"/>');
export const ORDER_BLOCK_ICON = draw(
    '<rect x="4" y="7.5" width="5" height="8" rx="1"/><path d="M6.5 4v3.5M6.5 15.5V19"/><rect x="11" y="7.5" width="9.5" height="8" rx="1"/>' + dotted([13.5, 11.5], [18, 11.5]),
);
export const LIQUIDITY_ICON = draw('<path d="M3 8h12" stroke-dasharray="2.5 2.5"/><path d="m16.5 4.5 4 4m0-4-4 4"/><path d="M3.5 20 8 13.5l4 3.5 5-8"/>');
