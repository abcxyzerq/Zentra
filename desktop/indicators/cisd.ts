// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from "indexlibraryy" (© tradeforopp).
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
    type TableCell,
    type TablePosition,
    type LineStyle,
} from '../../src/plugin';
import { sourceText } from '../../src/core/i18n/text';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import { COLOR, schema, defaults } from './shared';

export const CISD_TYPE = 'desktop.cisd';

const G = { cisd: 'CISD', table: 'Table' } as const;
const GROUPS = {
    [G.cisd]: msg('desktop.cisd.group.cisd', 'CISD'),
    [G.table]: msg('desktop.cisd.group.table', 'Table'),
};
const STYLE_OPTIONS = ['Solid (─)', 'Dotted (┈)', 'Dashed (╌)'];
const LEVEL_TIP = msg('desktop.cisd.text.tip', 'Text to be displayed next to the CISD level.');

const INPUTS = schema(
    [
        { key: 'bullishBreakColor', title: msg('desktop.cisd.bull', 'Bull CISD'), type: 'color', defval: COLOR.black, group: G.cisd, inline: 'bup' },
        { key: 'bullStr', title: '', type: 'string', defval: '+CISD', group: G.cisd, inline: 'bup', tooltip: LEVEL_TIP },
        { key: 'bullishAlerts', title: msg('desktop.cisd.alert', 'Alert?'), type: 'bool', defval: false, group: G.cisd, inline: 'bup', tooltip: msg('desktop.cisd.bullAlert.tip', 'Notify when price closes above the current +CISD level.') },
        { key: 'bearishBreakColor', title: msg('desktop.cisd.bear', 'Bear CISD'), type: 'color', defval: COLOR.black, group: G.cisd, inline: 'bep' },
        { key: 'bearStr', title: '', type: 'string', defval: '-CISD', group: G.cisd, inline: 'bep', tooltip: LEVEL_TIP },
        { key: 'bearishAlerts', title: msg('desktop.cisd.alert', 'Alert?'), type: 'bool', defval: false, group: G.cisd, inline: 'bep', tooltip: msg('desktop.cisd.bearAlert.tip', 'Notify when price closes below the current -CISD level.') },
        { key: 'lineWidth', title: msg('desktop.cisd.lineWidth', 'Line Width'), type: 'int', defval: 1, min: 1, max: 5, group: G.cisd },
        { key: 'lookAheadBars', title: msg('desktop.cisd.lookAhead', 'Line Extension Bars'), type: 'int', defval: 5, min: 1, max: 5, group: G.cisd },
        { key: 'styleOption', title: msg('desktop.cisd.lineStyle', 'Line Style'), type: 'string', defval: 'Solid (─)', options: STYLE_OPTIONS, group: G.cisd },
        { key: 'keepLevels', title: msg('desktop.cisd.keepLevels', 'Keep old CISD levels'), type: 'bool', defval: false, group: G.cisd },
        { key: 'showTable', title: msg('desktop.cisd.showTable', 'Enable stat table'), type: 'bool', defval: false, group: G.table },
        { key: 'tablePosition', title: msg('desktop.cisd.tablePosition', 'Table Position'), type: 'string', defval: 'Top Right', options: ['Top Right', 'Bottom Right', 'Middle Right', 'Bottom Center', 'Middle Left'], group: G.table },
    ],
    GROUPS,
);

/** Every input the CISD takes, as the settings dialog lists them. */
export const cisdInputs = () => INPUTS;

const TEXT = {
    state: msg('desktop.cisd.table.state', 'Current State'),
    bullish: msg('desktop.cisd.table.bullish', 'Bullish'),
    bearish: msg('desktop.cisd.table.bearish', 'Bearish'),
    bullishFormed: msg('desktop.cisd.alert.bullish', 'Bullish CISD Formed'),
    bearishFormed: msg('desktop.cisd.alert.bearish', 'Bearish CISD Formed'),
};

// The script's own position list maps "Middle Left" to the bottom-left corner.
const POSITION: Record<string, TablePosition> = {
    'Top Right': 'top_right',
    'Bottom Right': 'bottom_right',
    'Middle Right': 'middle_right',
    'Bottom Center': 'bottom_center',
    'Middle Left': 'bottom_left',
};

export interface CisdSettings {
    bullColor: string;
    bearColor: string;
    bullText: string;
    bearText: string;
    bullAlerts: boolean;
    bearAlerts: boolean;
    width: number;
    ahead: number;
    style: LineStyle;
    keep: boolean;
    table: boolean;
    position: TablePosition;
}

export function cisdSettings(inputs: Record<string, InputValue>): CisdSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const style = s('styleOption');
    return {
        bullColor: s('bullishBreakColor'),
        bearColor: s('bearishBreakColor'),
        bullText: s('bullStr'),
        bearText: s('bearStr'),
        bullAlerts: b('bullishAlerts'),
        bearAlerts: b('bearishAlerts'),
        width: Math.max(1, Math.round(n('lineWidth'))),
        ahead: Math.max(1, Math.round(n('lookAheadBars'))),
        style: style.startsWith('Dotted') ? 'dotted' : style.startsWith('Dashed') ? 'dashed' : 'solid',
        keep: b('keepLevels'),
        table: b('showTable'),
        position: POSITION[s('tablePosition')] ?? 'top_right',
    };
}

/** A CISD level, from the bar that set it to a few bars past the bar it last reached. */
export interface Level {
    x1: number;
    x2: number;
    y: number;
    /** The script draws a level made by a crossing in a monospace font. */
    mono: boolean;
    completed: boolean;
}

/**
 * The market structure and its pullbacks. `up` holds the +CISD levels at pullback tops, where a
 * close above forms a bullish CISD; `down` the -CISD levels at pullback bottoms, a close below them
 * a bearish one.
 */
export interface CisdState {
    top: number;
    bottom: number;
    bullish: boolean;
    up: Level[];
    down: Level[];
    bearPullback: boolean;
    bullPullback: boolean;
    potentialTop: number;
    potentialBottom: number;
    topIndex: number;
    bottomIndex: number;
    state: boolean;
}

export const freshCisd = (): CisdState => ({
    top: 0,
    bottom: 0,
    bullish: false,
    up: [],
    down: [],
    bearPullback: false,
    bullPullback: false,
    potentialTop: NaN,
    potentialBottom: NaN,
    topIndex: NaN,
    bottomIndex: NaN,
    state: false,
});

export const cloneCisd = (st: CisdState): CisdState => ({ ...st, up: st.up.map((l) => ({ ...l })), down: st.down.map((l) => ({ ...l })) });

export type CisdHandler = (bullish: boolean, level: Level) => void;

/** Advance the structure by bar `i` of `bars`. `onForm` hears a close through a level. */
export function stepCisd(st: CisdState, bars: readonly OHLCV[], i: number, s: CisdSettings, onForm?: CisdHandler): void {
    const bar = bars[i]!;
    const prev = bars[i - 1];
    const { open, high, low, close } = bar;
    const at = (k: number) => bars[k];
    const upLevel = (mono: boolean): Level => ({ x1: st.topIndex, x2: i + s.ahead, y: st.potentialTop, mono, completed: false });
    const downLevel = (mono: boolean): Level => ({ x1: st.bottomIndex, x2: i + s.ahead, y: st.potentialBottom, mono, completed: false });

    if (prev && prev.close > prev.open && !st.bearPullback) {
        st.bearPullback = true;
        st.potentialTop = prev.open;
        st.topIndex = i - 1;
    }
    if (prev && prev.close < prev.open && !st.bullPullback) {
        st.bullPullback = true;
        st.potentialBottom = prev.open;
        st.bottomIndex = i - 1;
    }
    if (st.bullPullback) {
        if (open < st.potentialBottom) {
            st.potentialBottom = open;
            st.bottomIndex = i;
        }
        if (close < open && open > st.potentialBottom) {
            st.potentialBottom = open;
            st.bottomIndex = i;
        }
    }
    if (st.bearPullback) {
        if (open > st.potentialTop) {
            st.potentialTop = open;
            st.topIndex = i;
        }
        if (close > open && open < st.potentialTop) {
            st.potentialTop = open;
            st.topIndex = i;
        }
    }
    if (low < st.bottom) {
        st.bottom = low;
        st.bullish = false;
        if (st.bearPullback && i - st.topIndex !== 0) {
            st.top = Math.max(at(st.topIndex)?.high ?? NaN, at(st.topIndex - 1)?.high ?? NaN);
            st.bearPullback = false;
            st.up.push(upLevel(false));
        } else if (prev && prev.close > prev.open && close < open) {
            st.top = prev.high;
            st.bearPullback = false;
            st.up.push(upLevel(false));
        }
    }
    if (high > st.top) {
        st.bullish = true;
        st.top = high;
        if (st.bullPullback && i - st.bottomIndex !== 0) {
            st.bottom = Math.min(at(st.bottomIndex)?.low ?? NaN, at(st.bottomIndex - 1)?.low ?? NaN);
            st.bullPullback = false;
            st.down.push(downLevel(false));
        } else if (prev && prev.close < prev.open && close > open) {
            st.bottom = prev.low;
            st.bullPullback = false;
            st.down.push(downLevel(false));
        }
    }
    if (st.down.length > 1 && !s.keep) st.down.shift();
    if (st.up.length > 1 && !s.keep) st.up.shift();
    const down = st.down[0];
    if (down && !down.completed) {
        if (close < down.y) {
            down.completed = true;
            onForm?.(false, down);
            st.up.push(upLevel(true));
            st.state = false;
        } else down.x2 = i + s.ahead;
    }
    const up = st.up[0];
    if (up && !s.keep && !up.completed) {
        if (close > up.y) {
            up.completed = true;
            onForm?.(true, up);
            st.down.push(downLevel(true));
            st.state = true;
        } else up.x2 = i + s.ahead;
    }
}

/** The drawings of a CISD state; `symbol` and `timeframe` head the table. */
export function renderCisd(st: CisdState, s: CisdSettings, symbol: string, timeframe: string): NativeIndicatorOutput {
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    const draw = (id: string, l: Level, color: string, text: string): void => {
        lines.push({ id, paneId: '', xloc: 'bar_index', x1: l.x1, y1: l.y, x2: l.x2, y2: l.y, extend: 'none', color, invisible: false, width: s.width, style: s.style, arrowLeft: false, arrowRight: false });
        labels.push({ id: `${id}.tag`, paneId: '', xloc: 'bar_index', x: l.x2, y: l.y, yloc: 'price', text, style: 'label_left', noFill: true, textColor: color, size: 'small', textAlign: 'center', fontFamily: l.mono ? 'monospace' : 'default', italic: true });
    };
    st.up.forEach((l, i) => Number.isFinite(l.y) && draw(`up.${l.x1}.${i}`, l, s.bullColor, s.bullText));
    st.down.forEach((l, i) => Number.isFinite(l.y) && draw(`down.${l.x1}.${i}`, l, s.bearColor, s.bearText));
    const out: NativeIndicatorOutput = { lines, labels };
    if (s.table) {
        const cell = (text: string, extra: Partial<TableCell> = {}): TableCell => ({ text, hAlign: 'center', vAlign: 'center', textSize: 'small', fontFamily: 'monospace', bold: true, italic: false, ...extra });
        const cells = [
            [cell(`${symbol}, ${timeframe} neo|`, { textSize: 'tiny', bold: false })],
            [cell(sourceText(TEXT.state), { textColor: '#FFFFFF', bgColor: COLOR.black })],
            [cell(sourceText(st.state ? TEXT.bullish : TEXT.bearish))],
        ];
        out.tables = [{ id: 'cisd.table', paneId: '', position: s.position, columns: 1, rows: cells.length, frameColor: COLOR.gray, frameWidth: 1, borderColor: COLOR.gray, borderWidth: 1, cells, merges: [] }];
    }
    return out;
}

/**
 * Change in state of delivery: the open of the last pullback before a break of structure, and the
 * close through it. Updated on every tick from a copy of the state at the last closed bar.
 */
export class CisdIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: CisdSettings | null = null;
    private state: CisdState = freshCisd();
    private closed = -1;
    private seen: { first: number; bar: OHLCV } | null = null;
    private readonly fired = new Set<string>();

    constructor(private readonly alert?: (text: string) => void) {}

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.setInputs(inputs);
    }

    onBars(): void {
        this.update(true);
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = cisdSettings(inputs);
        this.closed = -1;
        this.update(false);
    }

    suspend(): void {}

    resume(): void {
        this.update(false);
    }

    stop(): void {
        this.ctx = null;
    }

    private update(incremental: boolean): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const bars = ctx.bars();
        const n = bars.length;
        const at = this.seen && bars[this.closed];
        // The levels sit at bar indices: history landing in front shifts them, so fold again.
        if (this.closed < 0 || !at || bars[0]!.time !== this.seen!.first || at.time !== this.seen!.bar.time || at.close !== this.seen!.bar.close || at.high !== this.seen!.bar.high || at.low !== this.seen!.bar.low) {
            this.state = freshCisd();
            this.closed = -1;
            incremental = false;
        }
        const onForm: CisdHandler | undefined =
            incremental && ctx.live && this.alert
                ? (bullish, level) => {
                      if (bullish ? !s.bullAlerts : !s.bearAlerts) return;
                      const key = `${bullish}|${level.x1}|${level.y}`;
                      if (this.fired.has(key)) return;
                      this.fired.add(key);
                      this.alert!(`${ctx.symbol}: ${sourceText(bullish ? TEXT.bullishFormed : TEXT.bearishFormed)}`);
                  }
                : undefined;
        for (let i = this.closed + 1; i <= n - 2; i++) stepCisd(this.state, bars, i, s, onForm);
        if (n >= 2) {
            this.closed = n - 2;
            this.seen = { first: bars[0]!.time, bar: bars[n - 2]! };
        }
        const view = n ? cloneCisd(this.state) : this.state;
        if (n) stepCisd(view, bars, n - 1, s, onForm);
        ctx.emit(renderCisd(view, s, ctx.symbol, ctx.timeframe));
    }
}

export function cisdDescriptor(alert?: (text: string) => void): NativeIndicatorDescriptor {
    return {
        type: CISD_TYPE,
        title: msg('desktop.cisd.title', 'CISD'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: cisdInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new CisdIndicator(alert),
    };
}
