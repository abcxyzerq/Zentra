// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from "indexlibraryy" (© tradeforopp), whose opening-gap section is © fadizeidan.
import {
    msg,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type NativeIndicatorOutput,
    type InputValue,
    type OHLCV,
    type DrawingLine,
    type DrawingLabel,
    type DrawingLinefill,
    type BoxTextSize,
    type LineStyle,
} from '../../src/plugin';
import type { BarRange } from '../../src/core/ports/MarketDataFeed';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import { atr } from '../../src/core/native-indicators/classics/math';
import type { LocalizableInput } from '../../src/core/native-indicators/localize';
import { COLOR, LINE_STYLE, fade, schema, defaults, textSize, zoneOffset, wallClock, timeframeSeconds } from './shared';

export const OPENING_GAPS_TYPE = 'desktop.opening-gaps';

type Kind = 'NWOG' | 'NDOG' | 'NDOGrth';
const KINDS: readonly Kind[] = ['NWOG', 'NDOG', 'NDOGrth'];
const NAME: Record<Kind, string> = { NWOG: 'NWOG', NDOG: 'NDOG ETH', NDOGrth: 'NDOG RTH' };
/** The key of each kind's on/off switch and of its maximum count. */
export const SHOW_KEY: Record<Kind, string> = { NWOG: 'nwog_show', NDOG: 'ndog_show', NDOGrth: 'ndogrth_show' };
const MAX_KEY: Record<Kind, string> = { NWOG: 'max_week', NDOG: 'i_NDOG_settings_max_count', NDOGrth: 'i_NDOGrth_settings_max_count' };

const G = { NWOG: 'New Week Open Gap (NWOG)', NDOG: 'New Day Open Gap ETH (NDOG)', NDOGrth: 'New Day Open Gap RTH (NDOG)', advanced: 'NWOG / NDOG Advanced' } as const;
const GROUPS = {
    [G.NWOG]: msg('desktop.openingGaps.group.nwog', 'New Week Open Gap (NWOG)'),
    [G.NDOG]: msg('desktop.openingGaps.group.ndog', 'New Day Open Gap ETH (NDOG)'),
    [G.NDOGrth]: msg('desktop.openingGaps.group.ndogRth', 'New Day Open Gap RTH (NDOG)'),
    [G.advanced]: msg('desktop.openingGaps.group.advanced', 'NWOG / NDOG Advanced'),
};
const STYLES = ['⎯⎯⎯', '----', '····'];
const LABEL_SIZES = ['auto', 'tiny', 'small', 'normal', 'large', 'huge'];
const EXTEND = ['Always', 'Above and below only', 'Any that is near current price'];

/** One kind's inputs. The newest gap takes the first color of each pair, the older ones the second. */
function kindInputs(k: Kind, newest: string, older: string): LocalizableInput[] {
    const g = G[k];
    const key = (name: string) => `i_${k}_settings_${name}`;
    const out: LocalizableInput[] = [
        { key: SHOW_KEY[k], title: NAME[k], type: 'bool', defval: true, group: g, inline: '1' },
        { key: key('color_new'), title: '', type: 'color', defval: newest, group: g, inline: '1' },
        { key: key('color'), title: '', type: 'color', defval: older, group: g, inline: '1' },
        { key: key('style'), title: '', type: 'string', defval: '⎯⎯⎯', options: STYLES, group: g, inline: '1' },
        { key: key('size'), title: '', type: 'int', defval: 1, min: 1, max: 4, group: g, inline: '1' },
        { key: key('ce_color_new'), title: msg('desktop.openingGaps.ce', 'C.E.'), type: 'color', defval: newest, group: g, inline: '3' },
        { key: key('ce_color'), title: '', type: 'color', defval: older, group: g, inline: '3' },
        { key: key('ce_style'), title: '', type: 'string', defval: '····', options: STYLES, group: g, inline: '3' },
        { key: key('ce_size'), title: '', type: 'int', defval: 1, min: 1, max: 4, group: g, inline: '3' },
    ];
    if (k === 'NWOG') {
        out.push(
            { key: 'eh_show', title: msg('desktop.openingGaps.eventHorizon', 'Event Horizon'), type: 'bool', defval: true, group: g, inline: '4' },
            { key: key('EH_color'), title: '', type: 'color', defval: fade(COLOR.purple, 20), group: g, inline: '4' },
            { key: 'eh_style', title: '', type: 'string', defval: '----', options: STYLES, group: g, inline: '4' },
            { key: key('EH_size'), title: '', type: 'int', defval: 1, min: 1, max: 4, group: g, inline: '4' },
        );
    }
    out.push(
        { key: key('use_background'), title: msg('desktop.openingGaps.background', 'Background'), type: 'bool', defval: true, group: g, inline: '5' },
        { key: key('background_new'), title: '', type: 'color', defval: fade(newest, 95), group: g, inline: '5' },
        { key: key('background'), title: '', type: 'color', defval: fade(older, 95), group: g, inline: '5' },
        { key: key('label_show'), title: msg('desktop.openingGaps.label', 'Label'), type: 'bool', defval: true, group: g, inline: '2' },
        { key: key('label_color'), title: '', type: 'color', defval: COLOR.black, group: g, inline: '2' },
        { key: key('label_bgcolor'), title: '', type: 'color', defval: fade(COLOR.orange, 100), group: g, inline: '2' },
        { key: key('label_size'), title: '', type: 'string', defval: 'small', options: LABEL_SIZES, group: g, inline: '2' },
        { key: MAX_KEY[k], title: msg('desktop.openingGaps.maxCount', 'Maximum number'), type: 'int', defval: 5, min: 1, max: 50, group: g },
        { key: key('extend'), title: msg('desktop.openingGaps.extend', 'Extend Gaps'), type: 'string', defval: 'Always', options: EXTEND, group: g },
    );
    return out;
}

const INPUTS = schema(
    [
        ...kindInputs('NWOG', COLOR.purple, COLOR.black),
        ...kindInputs('NDOG', COLOR.green, COLOR.blue),
        ...kindInputs('NDOGrth', COLOR.orange, COLOR.red),
        { key: 'distance', title: msg('desktop.openingGaps.distance', 'Number of candles to use in calculation'), type: 'int', defval: 200, min: 1, group: G.advanced },
        { key: 'factor', title: msg('desktop.openingGaps.factor', 'Factor multiplier for distance test'), type: 'float', defval: 20, group: G.advanced },
        { key: 'buffer', title: msg('desktop.openingGaps.buffer', 'Buffer - Number of candles to extend by'), type: 'int', defval: 10, min: 0, group: G.advanced },
    ],
    GROUPS,
);

/** Every input the opening gaps take, as the settings dialog lists them. */
export const openingGapInputs = () => INPUTS;

interface KindSettings {
    show: boolean;
    color: string;
    colorNew: string;
    width: number;
    style: LineStyle;
    ceColor: string;
    ceColorNew: string;
    ceWidth: number;
    ceStyle: LineStyle;
    extend: string;
    ehShow: boolean;
    ehColor: string;
    ehStyle: LineStyle;
    ehWidth: number;
    max: number;
    background: string | null;
    backgroundNew: string | null;
    labelShow: boolean;
    labelSize: BoxTextSize;
    labelColor: string;
    labelBg: string;
}

export interface GapSettings {
    intraday: boolean;
    /** The chart's bar length in ms. */
    step: number;
    kinds: Record<Kind, KindSettings>;
    distance: number;
    factor: number;
    buffer: number;
}

export function gapSettings(inputs: Record<string, InputValue>, chartTimeframe: string): GapSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key] ?? ''));
    const n = (key: string) => num(inputs, key, Number(d[key] ?? 1));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const kind = (k: Kind): KindSettings => {
        const key = (name: string) => `i_${k}_settings_${name}`;
        const bg = b(key('use_background'));
        return {
            show: b(SHOW_KEY[k]),
            color: s(key('color')),
            colorNew: s(key('color_new')),
            width: n(key('size')),
            style: LINE_STYLE[s(key('style'))] ?? 'solid',
            ceColor: s(key('ce_color')),
            ceColorNew: s(key('ce_color_new')),
            ceWidth: n(key('ce_size')),
            ceStyle: LINE_STYLE[s(key('ce_style'))] ?? 'dotted',
            extend: s(key('extend')),
            ehShow: k === 'NWOG' && b('eh_show'),
            ehColor: s(key('EH_color')),
            ehStyle: LINE_STYLE[s('eh_style')] ?? 'dashed',
            ehWidth: n(key('EH_size')),
            max: Math.max(1, Math.round(n(MAX_KEY[k]))),
            background: bg ? s(key('background')) : null,
            backgroundNew: bg ? s(key('background_new')) : null,
            labelShow: b(key('label_show')),
            labelSize: textSize(s(key('label_size'))),
            labelColor: s(key('label_color')),
            labelBg: s(key('label_bgcolor')),
        };
    };
    const seconds = timeframeSeconds(chartTimeframe);
    return {
        intraday: seconds < 86_400,
        step: seconds * 1000,
        kinds: { NWOG: kind('NWOG'), NDOG: kind('NDOG'), NDOGrth: kind('NDOGrth') },
        distance: Math.max(1, Math.round(n('distance'))),
        factor: n('factor'),
        buffer: Math.max(0, Math.round(n('buffer'))) + 1,
    };
}

/** One opening gap: `open` is the price it opened at, `close` the price before it. */
export interface Gap {
    name: string;
    date: string;
    open: number;
    close: number;
    /** Where the gap's lines start. */
    openTime: number;
    /** A daily gap opened on a Sunday hides behind the week's gap when that one shows. */
    sunday: boolean;
}

const DAY = 86_400_000;
const MIN = 60_000;
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const isSunday = (t: number) => new Date(t).getUTCDay() === 0;
const dateName = (t: number) => {
    const d = new Date(t);
    return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
};

/** `prevClose` to `open` as a gap, newest first in `list`, keeping at most `max`. */
function addGap(list: Gap[], max: number, name: string, prevClose: number, open: number, openTime: number, at: number, sunday: boolean): void {
    list.unshift({ name, date: dateName(at), open, close: prevClose, openTime, sunday });
    if (list.length > max) list.pop();
}

/** The week's opening gaps of closed bars: the first Sunday bar against the bar before it. The chart's symbols run on UTC. */
export function weekGaps(bars: readonly OHLCV[], max: number): Gap[] {
    const out: Gap[] = [];
    for (let i = 1; i < bars.length; i++) {
        const b = bars[i]!;
        const p = bars[i - 1]!;
        if (isSunday(b.time) && !isSunday(p.time)) addGap(out, max, NAME.NWOG, p.close, b.open, p.time, b.time, true);
    }
    return out;
}

/** The day's opening gaps of closed bars: the first bar of a UTC day against the bar before it. */
export function dayGaps(bars: readonly OHLCV[], max: number): Gap[] {
    const out: Gap[] = [];
    for (let i = 1; i < bars.length; i++) {
        const b = bars[i]!;
        const p = bars[i - 1]!;
        if (Math.floor(b.time / DAY) !== Math.floor(p.time / DAY) && b.open !== p.close) addGap(out, max, NAME.NDOG, p.close, b.open, p.time, b.time, isSunday(b.time));
    }
    return out;
}

const ny = zoneOffset('America/New_York');

/**
 * The regular session's daily gaps: the close of the 16:14 New York minute against the open at 18:00.
 * `bars` are of `step` ms, a step that divides 15 minutes, so they hold both minutes' edges.
 */
export function rthGaps(bars: readonly OHLCV[], step: number, max: number): Gap[] {
    const out: Gap[] = [];
    let prior = NaN;
    let priorTime = NaN;
    for (const b of bars) {
        const { minute } = wallClock(b.time, ny);
        const second = Math.floor(((b.time + ny(b.time)) % MIN) / 1000);
        const end = minute * 60 + second + step / 1000;
        if (end === (16 * 60 + 15) * 60) {
            prior = b.close;
            priorTime = b.time + step - MIN;
        }
        if (minute === 18 * 60 && second === 0) {
            if (Number.isFinite(prior) && priorTime < b.time) addGap(out, max, NAME.NDOGrth, prior, b.open, b.time, priorTime, isSunday(b.time));
            prior = priorTime = NaN;
        }
    }
    return out;
}

/** Whether bars of `step` ms carry the 16:15 and 18:00 New York edges themselves. */
export const holdsRthEdges = (step: number) => step > 0 && step <= 15 * MIN && (15 * MIN) % step === 0;

const median = (v: number[]): number => {
    const s = [...v].sort((a, b) => a - b);
    const m = s.length >> 1;
    return s.length % 2 ? s[m]! : (s[m - 1]! + s[m]!) / 2;
};

const SPACING = 500;

/**
 * Half the twice-smoothed median bar range: a gap narrower than this gets one label instead of two.
 * The median runs over the last closed bars; NaN until there are enough bars to smooth.
 */
export function labelSpacing(bars: readonly OHLCV[]): number {
    const n = bars.length;
    const first = n - (2 * SPACING - 1);
    if (n < 2 || first < 0) return NaN;
    const medians: number[] = [];
    for (let j = first; j < n; j++) {
        const to = Math.min(j, n - 2);
        const window: number[] = [];
        for (let k = Math.max(0, to - SPACING + 1); k <= to; k++) window.push(bars[k]!.high - bars[k]!.low);
        medians.push(median(window));
    }
    const once: number[] = [];
    for (let j = SPACING - 1; j < medians.length; j++) {
        let sum = 0;
        for (let k = j - SPACING + 1; k <= j; k++) sum += medians[k]!;
        once.push(sum / SPACING);
    }
    return (once.reduce((a, b) => a + b, 0) / SPACING) * 0.5;
}

/** How far past the bar a gap may sit and still count as near: the ATR plus the scaled deviation of bar ranges. */
export function nearDistance(bars: readonly OHLCV[], len: number, factor: number): number {
    const n = bars.length;
    if (n < len) return NaN;
    const a = atr(bars, len)[n - 1] ?? NaN;
    let sum = 0;
    for (let k = n - len; k < n; k++) sum += bars[k]!.high - bars[k]!.low;
    const mean = sum / len;
    let sq = 0;
    for (let k = n - len; k < n; k++) sq += (bars[k]!.high - bars[k]!.low - mean) ** 2;
    return a + Math.sqrt(sq / len) * factor;
}

/** The gap nearest above `price`, by its upper edge. */
function above(gaps: readonly Gap[], price: number): number | null {
    let delta = -1;
    let found: number | null = null;
    for (let i = gaps.length - 1; i >= 0; i--) {
        const mark = Math.max(gaps[i]!.open, gaps[i]!.close);
        if (price < mark) {
            const d = mark - price;
            if (delta === -1) delta = d;
            if (d <= delta) {
                delta = d;
                found = i;
            }
        }
    }
    return found;
}

/** The gap nearest below `price`, by its lower edge. */
function below(gaps: readonly Gap[], price: number): number | null {
    let delta = -1;
    let found: number | null = null;
    for (let i = 0; i < gaps.length; i++) {
        const mark = Math.min(gaps[i]!.open, gaps[i]!.close);
        if (price > mark) {
            const d = price - mark;
            if (delta === -1) delta = d;
            if (d <= delta) {
                delta = d;
                found = i;
            }
        }
    }
    return found;
}

export interface GapView {
    gaps: Record<Kind, readonly Gap[]>;
    /** The bar the gaps are drawn against, and the bar's length on the chart. */
    last: OHLCV;
    dt: number;
    near: number;
    spacing: number;
}

/** The drawings of the gaps as they stand against the last bar. */
export function renderGaps(v: GapView, s: GapSettings): NativeIndicatorOutput {
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    const linefills: DrawingLinefill[] = [];
    const { last } = v;
    const right = last.time + v.dt * s.buffer;
    const line = (id: string, x1: number, y: number, color: string, width: number, style: LineStyle): DrawingLine => ({
        id, paneId: '', xloc: 'bar_time', x1, y1: y, x2: right, y2: y, extend: 'none', color, invisible: false, width, style, arrowLeft: false, arrowRight: false,
    });
    for (const k of KINDS) {
        const ks = s.kinds[k];
        if (!ks.show) continue;
        const gaps = v.gaps[k];
        const nearestOnly = ks.extend === 'Above and below only';
        const a = nearestOnly || ks.ehShow ? above(gaps, last.close) : null;
        const b = nearestOnly || ks.ehShow ? below(gaps, last.close) : null;
        gaps.forEach((g, i) => {
            const hi = Math.max(g.open, g.close);
            const lo = Math.min(g.open, g.close);
            const overBar = lo - last.high;
            const underBar = last.low - hi;
            const nearPrice = (overBar > 0 && overBar < v.near) || (underBar > 0 && underBar < v.near);
            const selected = nearestOnly ? i === a || i === b : ks.extend === 'Always' || nearPrice;
            if (!selected) return;
            if (k !== 'NWOG' && g.sunday && s.kinds.NWOG.show) return;
            const current = i === 0;
            const id = `${k}.${g.openTime}`;
            const mid = (g.open + g.close) / 2;
            const top = line(`${id}.top`, g.openTime, hi, current ? ks.colorNew : ks.color, ks.width, ks.style);
            const bottom = line(`${id}.bottom`, g.openTime, lo, current ? ks.colorNew : ks.color, ks.width, ks.style);
            lines.push(top, bottom, line(`${id}.ce`, g.openTime, mid, current ? ks.ceColorNew : ks.ceColor, ks.ceWidth, ks.ceStyle));
            const fill = current ? ks.backgroundNew : ks.background;
            if (fill) linefills.push({ id: `${id}.fill`, paneId: '', line1: top, line2: bottom, color: fill });
            if (!ks.labelShow) return;
            const label = (part: string, y: number, text: string): void => {
                labels.push({ id: `${id}.${part}`, paneId: '', xloc: 'bar_time', x: right, y, yloc: 'price', text, style: 'label_left', color: ks.labelBg, textColor: ks.labelColor, size: ks.labelSize, textAlign: 'center', fontFamily: 'default' });
            };
            if (hi - lo >= v.spacing) {
                label('high', hi, `${g.name} high - ${g.date}`);
                label('low', lo, `${g.name} low - ${g.date}`);
            } else label('name', mid, `${g.name} - ${g.date}`);
        });
        const ga = a === null ? null : gaps[a];
        const gb = b === null ? null : gaps[b];
        if (ks.ehShow && ga && gb && Math.min(ga.open, ga.close) > Math.max(gb.open, gb.close)) {
            const y = (Math.min(ga.open, ga.close) + Math.max(gb.open, gb.close)) / 2;
            lines.push(line(`${k}.eh`, Math.max(ga.openTime, gb.openTime), y, ks.ehColor, ks.ehWidth, ks.ehStyle));
        }
    }
    return { lines, labels, linefills };
}

/**
 * The week's and the day's opening gaps, recounted when a bar closes and drawn against every tick.
 * On a chart whose bars do not hold the regular session's 16:15 and 18:00 edges, the daily RTH gaps
 * come from 15-minute bars of the same symbol.
 */
export class OpeningGapsIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: GapSettings | null = null;
    private gaps: Record<Kind, Gap[]> = { NWOG: [], NDOG: [], NDOGrth: [] };
    private spacing = NaN;
    /** The closed bars the gaps were counted from: their count, first and last bar. */
    private counted: { n: number; first: number; last: OHLCV } | null = null;
    private quarters: OHLCV[] | null = null;
    /** The newest chart bar end the 15-minute bars were asked up to. */
    private askedTo = -Infinity;
    private pending = false;
    private token = 0;

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.setInputs(inputs);
    }

    onBars(): void {
        this.update();
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = gapSettings(inputs, this.ctx.timeframe);
        this.counted = null;
        this.askedTo = -Infinity;
        this.update();
    }

    suspend(): void {}

    resume(): void {
        this.update();
    }

    stop(): void {
        this.ctx = null;
        this.token++;
    }

    private update(): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const bars = ctx.bars();
        const n = bars.length;
        if (!s.intraday || n < 2) {
            ctx.emit({});
            return;
        }
        const c = this.counted;
        const lastClosed = bars[n - 2]!;
        if (!c || c.n !== n - 1 || c.first !== bars[0]!.time || c.last.time !== lastClosed.time || c.last.close !== lastClosed.close || c.last.open !== lastClosed.open) this.count(bars);
        const last = bars[n - 1]!;
        ctx.emit(renderGaps({ gaps: this.gaps, last, dt: last.time - bars[n - 2]!.time, near: nearDistance(bars, s.distance, s.factor), spacing: this.spacing }, s));
    }

    private count(bars: readonly OHLCV[]): void {
        const s = this.settings!;
        const closed = bars.slice(0, -1);
        const k = s.kinds;
        this.gaps.NWOG = k.NWOG.show ? weekGaps(closed, k.NWOG.max) : [];
        this.gaps.NDOG = k.NDOG.show ? dayGaps(closed, k.NDOG.max) : [];
        this.gaps.NDOGrth = [];
        if (k.NDOGrth.show) {
            if (holdsRthEdges(s.step)) this.gaps.NDOGrth = rthGaps(closed, s.step, k.NDOGrth.max);
            else {
                const end = closed[closed.length - 1]!.time + s.step;
                const q = this.quarters;
                if (q) this.gaps.NDOGrth = rthGaps(q.filter((b) => b.time + 15 * MIN <= end), 15 * MIN, k.NDOGrth.max);
                // Asked again only when bars closed past the last answer, so a short answer cannot loop.
                if (end > this.askedTo && (!q || !q.length || q[q.length - 1]!.time + 30 * MIN < end)) {
                    this.askedTo = end;
                    void this.fetchQuarters(bars[0]!.time, bars[bars.length - 1]!.time);
                }
            }
        }
        this.spacing = labelSpacing(bars);
        this.counted = { n: closed.length, first: bars[0]!.time, last: closed[closed.length - 1]! };
    }

    private async fetchQuarters(from: number, lastTime: number): Promise<void> {
        const ctx = this.ctx;
        if (!ctx || this.pending) return;
        const resolved = ctx.data.resolve(ctx.symbol);
        const provider = resolved && ctx.data.providerInstance(resolved.provider);
        // No source for the symbol: the RTH gaps stay empty instead of asking on every bar.
        if (!resolved || !provider) {
            this.quarters = [];
            return;
        }
        const token = ++this.token;
        this.pending = true;
        const range: BarRange = { from, limit: Math.min(50_000, Math.ceil((lastTime - from) / (15 * MIN)) + 8) };
        if (ctx.session) range.session = ctx.session;
        if (!ctx.live) range.to = lastTime;
        let got: OHLCV[] = [];
        try {
            got = await provider.getBars(resolved.ticker, '15', range);
        } catch (e) {
            console.warn(`[desktop] 15 minute bars for the RTH gaps failed to load (${e instanceof Error ? e.message : String(e)})`);
        } finally {
            this.pending = false;
        }
        if (token !== this.token || this.ctx !== ctx) return;
        // A failed answer keeps what an earlier one gave.
        if (got.length || !this.quarters) this.quarters = got;
        this.counted = null;
        this.update();
    }
}

export function openingGapsDescriptor(): NativeIndicatorDescriptor {
    return {
        type: OPENING_GAPS_TYPE,
        title: msg('desktop.openingGaps.title', 'Opening Gaps'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: openingGapInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new OpeningGapsIndicator(),
    };
}
