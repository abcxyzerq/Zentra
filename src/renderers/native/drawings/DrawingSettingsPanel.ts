import type { VelaTheme } from '../../../core/options';
import { msg } from '../../../core/i18n/message';
import { textOf } from '../../../core/i18n/text';
import type { MessageLike, Translator } from '../../../core/i18n/types';
import type { Drawing, DrawingToolDefaults, DrawingToolTemplate, SerializedDrawing, SettingsField } from '../../../core/drawings';
import { textAlignOf } from '../../../core/drawings';
import {
    DEFAULT_DRAWING_COLOR,
    FIB_PRESETS,
    FibLevels,
    FibRetracement,
    FixedRangeVolumeProfile,
    MachFigure,
    LINE_STYLE_OPTIONS,
    POSITION_STATS,
    POSITION_STAT_LABELS,
    PositionTool,
    TEXT_SIZE_OPTIONS,
    TIMEFRAME_BANDS,
    builtinToolTemplates,
    clonePlain,
    effectiveFillColor,
    getDrawingType,
    magnifierTimeframesBelow,
    matchFibPreset,
    timeframeBandOf,
} from '../../../core/drawings';
import { applyChromeTokens } from '../../shared/theme-tokens';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createButton } from '@luxalgo/vela-ui/button';
import { createInput } from '@luxalgo/vela-ui/input';
import { Popover, closeOpenPopovers } from '@luxalgo/vela-ui/popover';
import { buildFieldControl, fieldGrid } from '@luxalgo/vela-ui/field';
import { TextArea } from '@luxalgo/vela-ui/text-area';
import { buildColorPicker } from '@luxalgo/vela-ui/color-picker';
import { formatTimeStamp, valueDecimals } from '../chrome/ticks';
import { buildPositionInputs } from './DrawingSettingsSections';
import { contrastColor } from '../../shared/drawing-geometry';
import type { PopupAnchor, SettingsActions, SettingsPatch } from './DrawingSettingsPopup';
import { withKitTranslator } from '@luxalgo/vela-ui/kit-text';
import { css } from '@luxalgo/vela-ui/css';
import { disposeWithin } from '@luxalgo/vela-ui/dispose';
import { t } from '@luxalgo/vela-ui/t';


const TEXT = {
    settings: msg('drawing.settings.settings', 'Settings'),
    cancel: msg('drawing.settings.cancel', 'Cancel'),
    ok: msg('drawing.settings.ok', 'OK'),
    inputs: msg('drawing.settings.inputs', 'Inputs'),
    stats: msg('drawing.settings.stats', 'Stats'),
    none: msg('drawing.settings.none', 'None'),
    lineColor: msg('drawing.settings.lineColor', 'Line color'),
    lineWidth: msg('drawing.settings.lineWidth', 'Line width'),
    line: msg('drawing.settings.line', 'Line'),
    style: msg('drawing.settings.style', 'Style'),
    lineStyle: msg('drawing.settings.lineStyle', 'Line style'),
    dontExtend: msg('drawing.settings.dontExtend', "Don't extend"),
    extendLeft: msg('drawing.settings.extendLeft', 'Extend left'),
    extendRight: msg('drawing.settings.extendRight', 'Extend right'),
    extendBothWays: msg('drawing.settings.extendBothWays', 'Extend both ways'),
    extend: msg('drawing.settings.extend', 'Extend'),
    startArrow: msg('drawing.settings.startArrow', 'Start arrow'),
    endArrow: msg('drawing.settings.endArrow', 'End arrow'),
    arrow: msg('drawing.settings.arrow', 'Arrow'),
    fill: msg('drawing.settings.fill', 'Fill'),
    text: msg('drawing.settings.text', 'Text'),
    coordinates: msg('drawing.settings.coordinates', 'Coordinates'),
    visibility: msg('drawing.settings.visibility', 'Visibility'),
    template: msg('drawing.settings.template', 'Template'),
    numbers: msg('drawing.settings.numbers', 'Numbers'),
    numbersSize: msg('drawing.settings.numbersSize', 'Numbers size'),
    labels: msg('drawing.settings.labels', 'Labels'),
    labelsSize: msg('drawing.settings.labelsSize', 'Labels size'),
    levelSet: msg('drawing.settings.levelSet', 'Level set'),
    ratios: msg('drawing.settings.ratios', 'Ratios'),
    prices: msg('drawing.settings.prices', 'Prices'),
    background: msg('drawing.settings.background', 'Background'),
    reverse: msg('drawing.settings.reverse', 'Reverse'),
    fibLogScale: msg('drawing.settings.fibLogScale', 'Fib levels based on log scale'),
    show: msg('drawing.settings.show', 'Show'),
    labelSide: msg('drawing.settings.labelSide', 'Label side'),
    left: msg('drawing.settings.left', 'Left'),
    right: msg('drawing.settings.right', 'Right'),
    levels: msg('drawing.settings.levels', 'Levels'),
    addALabel: msg('drawing.settings.addALabel', 'Add a label'),
    alignment: msg('drawing.settings.alignment', 'Alignment'),
    horizontalAlignment: msg('drawing.settings.horizontalAlignment', 'Horizontal alignment of the text'),
    verticalAlignment: msg('drawing.settings.verticalAlignment', 'Vertical alignment of the text'),
    alignLeft: msg('drawing.settings.alignLeft', 'Left'),
    alignCenter: msg('drawing.settings.alignCenter', 'Center'),
    alignRight: msg('drawing.settings.alignRight', 'Right'),
    alignTop: msg('drawing.settings.alignTop', 'Top'),
    alignMiddle: msg('drawing.settings.alignMiddle', 'Middle'),
    alignInside: msg('drawing.settings.alignInside', 'Inside'),
    alignBottom: msg('drawing.settings.alignBottom', 'Bottom'),
    textColor: msg('drawing.settings.textColor', 'Text color'),
    bold: msg('drawing.settings.bold', 'Bold'),
    italic: msg('drawing.settings.italic', 'Italic'),
    intraday: msg('drawing.settings.intraday', 'Intraday'),
    n1HAndUp: msg('drawing.settings.n1HAndUp', '1H and up'),
    showOn: msg('drawing.settings.showOn', 'Show on'),
    all: msg('drawing.settings.all', 'All'),
    custom: msg('drawing.settings.custom', 'Custom'),
    chartTimeframe: msg('drawing.settings.chartTimeframe', "The chart's timeframe"),
    hiddenOnEveryTimeframe: msg('drawing.settings.hiddenOnEveryTimeframe', 'Hidden on every timeframe.'),
    hiddenOnThisTimeframe: msg('drawing.settings.hiddenOnThisTimeframe', "Hidden on this chart's timeframe."),
    styles: msg('drawing.settings.styles', 'Styles'),
    saveTemplateAs: msg('drawing.settings.saveTemplateAs', 'Save drawing template as…'),
    applyDefaultTemplate: msg('drawing.settings.applyDefaultTemplate', 'Apply default drawing template'),
    saveTemplateTitle: msg('drawing.settings.saveTemplateTitle', 'Save drawing template'),
    newTemplateName: msg('drawing.settings.newTemplateName', 'New template name'),
    confirmation: msg('drawing.settings.confirmation', 'Confirmation'),
    replaceTemplate: msg('drawing.settings.replaceTemplate', 'Drawing template "{name}" already exists. Do you really want to replace it?'),
    no: msg('drawing.settings.no', 'No'),
    yes: msg('drawing.settings.yes', 'Yes'),
    pointTime: msg('drawing.settings.pointTime', 'Time'),
    pointPrice: msg('drawing.settings.pointPrice', 'Price'),
    pointPriceTitle: msg('drawing.settings.pointPriceTitle', 'Point {point} price'),
    level: msg('drawing.settings.level', 'Level {n}'),
    levelColor: msg('drawing.settings.levelColor', 'Level {n} color'),
    styleTitle: msg('drawing.settings.styleTitle', 'Style: {name}'),
    deleteStyle: msg('drawing.settings.deleteStyle', 'Delete {name}'),
    save: msg('drawing.settings.save', 'Save'),
    normal: msg('drawing.settings.normal', 'Normal'),
};


/** What the panel needs from the chart beyond the drawing itself. */
export interface DrawingPanelEnv {
    /** One chart bar in ms — marks the chart's own timeframe in the "Show on" picker. */
    chartBarMs(): number;
    /** The chart's time zone — point times read the same as the time axis. */
    timeZone(): string;
    /** Decimals of the symbol's price increment, or null when unknown. */
    priceDecimals(): number | null;
    /** The chart's translator (labels, hints and menus read in its language). Absent: English. */
    i18n?(): Translator;
    /** Where the panel mounts instead of the plot (a multi-chart shell's root), so it is not
     *  clipped by one cell. Absent or null: the plot. */
    dialogHost?(): HTMLElement | null;
}

/** The tools whose label can slide along the line and sit under it. */
/** Tools whose points are not worth listing: a free-hand stroke, a line with no price, or a
 *  position (its own section edits entry, stop and target). */
const NO_POINTS = new Set(['freehand', 'highlighter', 'vline', 'position', 'shortposition']);
const MAX_POINTS = 8;
/** The least height (px) the panel takes beside the toolbar; with less it sits over it. */
const MIN_ROOM = 200;
const LEVEL_PATHS = new Set(['showRatios']);

/** "Show on" shortcuts, as timeframe bands. */
const INTRADAY = ['s', '1', '5', '15', '60', '240'];
const HIGHER = ['60', '240', 'D', 'W', 'M'];
type ShowMode = 'all' | 'intraday' | 'higher' | 'custom';

/** Which folds are open, per tool — remembered for the session so a panel reopens as it was left. */
/** The settings tab last shown for each tool: the panel reopens on it. */
const lastTab = new Map<string, Tab>();
const TABS = ['inputs', 'style', 'text', 'coordinates', 'visibility'] as const;
type Tab = (typeof TABS)[number];
const TAB_LABEL: Record<Tab, MessageLike> = { inputs: TEXT.inputs, style: TEXT.style, text: TEXT.text, coordinates: TEXT.coordinates, visibility: TEXT.visibility };

const STYLE_ID = 'vela-dsp-styles';
const STYLE_REV = '5';

const CHEVRON_DOWN = '<svg viewBox="0 0 12 12" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m2.5 4.5 3.5 3.5 3.5-3.5"/></svg>';
const CROSS = '<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="m4.5 4.5 7 7M11.5 4.5l-7 7"/></svg>';
const ARROW_START = '<svg viewBox="0 0 18 14" width="18" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 7h14M6 3.5 2 7l4 3.5"/></svg>';
const ARROW_END = '<svg viewBox="0 0 18 14" width="18" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 7h14M12 3.5 16 7l-4 3.5"/></svg>';
/** The settings paths one line button edits; any may be absent. */
interface LineParts {
    color?: string;
    width?: SettingsField;
    style?: string;
    /** The color shown while the path holds none (a theme-following default). */
    fallback?: () => string;
}
const widthIcon = (w: number): string => `<svg viewBox="0 0 18 14" width="18" height="14"><rect x="2" y="${7 - w / 2}" width="14" height="${w}" rx="${w / 2}" fill="currentColor"/></svg>`;
const dashIcon = (s: string): string =>
    `<svg viewBox="0 0 18 14" width="18" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-dasharray="${s === 'dashed' ? '4 3' : s === 'dotted' ? '0.1 3.5' : '0'}"><path d="M2 7h14"/></svg>`;

function ensureStyles(): void {
    if (typeof document === 'undefined') return;
    const existing = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
    if (existing?.dataset.rev === STYLE_REV) return;
    const s = existing ?? document.createElement('style');
    s.id = STYLE_ID;
    s.dataset.rev = STYLE_REV;
    s.textContent = css`@layer vela.chrome {

.vela-dsp-pass { pointer-events: none !important; }
.vela-dialog.vela-dsp { pointer-events: auto; width: 360px; min-width: 0; max-width: calc(100% - 24px); max-height: calc(100% - 24px); font-size: 13px; }
.vela-dsp .vela-dialog-header { padding: 8px 8px 8px 16px; gap: 6px; }
.vela-dsp .vela-dialog-title { font-size: 15px; line-height: 22px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-dsp .vela-dialog-footer { padding: 10px 12px; display: flex; justify-content: flex-end; align-items: center; gap: 8px; border-top: 1px solid ${t.border}; }
.vela-dsp-tabs { flex: none; padding: 0 16px; border-bottom: 1px solid ${t.border}; }
.vela-dsp-scroll { overflow-y: auto; overflow-x: hidden; flex: 1 1 auto; min-height: 0; }
.vela-dsp-block { padding: 10px 16px; display: flex; flex-direction: column; gap: 6px; }
.vela-dsp-block + .vela-dsp-block { border-top: 1px solid ${t.border}; }
.vela-dsp-h { font-size: 11px; font-weight: 600; letter-spacing: 0.05em; text-transform: uppercase; color: ${t.fg.muted}; }
.vela-dsp-row { display: flex; align-items: center; gap: 8px; min-height: 30px; }
.vela-dsp-row[hidden] { display: none; }
.vela-dsp-lab { flex: 0 0 96px; color: ${t.fg.muted}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.vela-dsp-row > .vela-dsp-lab + * { min-width: 0; }
.vela-dsp-spacer { flex: 1; }
.vela-dsp-row[data-toggle] > .vela-dsp-lab { flex: 1 1 auto; color: ${t.fg}; cursor: pointer; user-select: none; }
.vela-dsp-row > .vela-select { flex: 1 1 auto; min-width: 0; }
.vela-dsp-lb { all: unset; box-sizing: border-box; cursor: pointer; flex: none; height: 28px; padding: 0 6px; display: inline-flex; align-items: center; gap: 6px; border: 1px solid ${t.border.strong}; border-radius: ${t.radius.md}; color: ${t.fg.muted}; }
.vela-dsp-lb:hover, .vela-dsp-lb[aria-expanded='true'] { background: ${t.hover}; border-color: ${t.fg.muted}; }
.vela-dsp-lb:focus-visible { outline: 2px solid ${t.selected.bg}; outline-offset: 1px; }
.vela-dsp-lb-sw { flex: none; box-sizing: border-box; width: 16px; height: 16px; border-radius: ${t.radius.sm}; border: 1px solid ${t.border.strong}; }
.vela-dsp-lb > svg { flex: none; display: block; }
.vela-dsp-lpop { padding: 10px; display: flex; flex-direction: column; gap: 8px; }
.vela-dsp-multi { all: unset; box-sizing: border-box; cursor: pointer; flex: 1 1 auto; min-width: 0; height: 32px; padding: 0 8px 0 12px; display: flex; align-items: center; gap: 6px; border: 1px solid ${t.border.strong}; border-radius: ${t.radius.md}; color: ${t.fg}; }
.vela-dsp-multi > span:first-child { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-dsp-multi:hover, .vela-dsp-multi[aria-expanded='true'] { border-color: ${t.fg.muted}; }
.vela-dsp-multi:focus-visible { outline: 2px solid ${t.selected.bg}; outline-offset: 1px; }
.vela-dsp-checks { gap: 2px; min-width: 200px; max-height: 320px; overflow-y: auto; }
.vela-dsp-ends { display: inline-flex; gap: 4px; flex: none; }
.vela-dsp-end { all: unset; box-sizing: border-box; cursor: pointer; width: 28px; height: 28px; border-radius: ${t.radius.md}; border: 1px solid ${t.border.strong}; display: flex; align-items: center; justify-content: center; color: ${t.fg.muted}; }
.vela-dsp-end:hover { color: ${t.fg.bright}; border-color: ${t.fg.muted}; }
.vela-dsp-end[aria-pressed='true'] { background: ${t.active}; border-color: transparent; color: ${t.fg.bright}; }
.vela-dsp-end:focus-visible { outline: 2px solid ${t.selected.bg}; outline-offset: 1px; }
.vela-dsp-seg { display: inline-flex; flex: none; border: 1px solid ${t.border.strong}; border-radius: ${t.radius.md}; overflow: hidden; }
.vela-dsp-seg[data-full] { display: flex; flex: 1; }
.vela-dsp-seg > button { all: unset; box-sizing: border-box; cursor: pointer; height: 28px; min-width: 32px; padding: 0 8px; display: flex; align-items: center; justify-content: center; color: ${t.fg.muted}; white-space: nowrap; }
.vela-dsp-seg[data-full] > button { flex: 1 1 0; min-width: 0; }
.vela-dsp-seg > button + button { border-inline-start: 1px solid ${t.border}; }
.vela-dsp-seg > button:hover { background: ${t.hover}; color: ${t.fg.bright}; }
.vela-dsp-seg > button[aria-pressed='true'] { background: ${t.active}; color: ${t.fg.bright}; }
.vela-dsp-seg > button:focus-visible { outline: 2px solid ${t.selected.bg}; outline-offset: -2px; }
.vela-dsp-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.vela-dsp-chip { all: unset; box-sizing: border-box; cursor: pointer; height: 26px; padding: 0 10px; border-radius: 13px; border: 1px solid ${t.border.strong}; color: ${t.fg.muted}; display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
.vela-dsp-chip:hover { color: ${t.fg.bright}; border-color: ${t.fg.muted}; }
.vela-dsp-chip[aria-pressed='true'] { background: ${t.active}; border-color: transparent; color: ${t.fg.bright}; }
.vela-dsp-chip:focus-visible { outline: 2px solid ${t.selected.bg}; outline-offset: 1px; }
.vela-dsp-note { font-size: 12px; color: ${t.fg.muted}; line-height: 1.45; }
.vela-dsp-pt { display: grid; grid-template-columns: 34px minmax(0, 120px) minmax(0, 1fr); align-items: center; gap: 8px; min-height: 30px; }
.vela-dsp-pt-k { font-weight: 600; color: ${t.fg.muted}; }
.vela-dsp-pt-t { color: ${t.fg.muted}; font-size: 12px; text-align: end; font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.vela-dsp-tf[hidden], .vela-dsp-note[hidden] { display: none; }
.vela-dsp-tf { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 4px; }
.vela-dsp-tf > button { all: unset; box-sizing: border-box; cursor: pointer; position: relative; height: 28px; border-radius: ${t.radius.md}; border: 1px solid ${t.border.strong}; color: ${t.fg.muted}; display: flex; align-items: center; justify-content: center; font-variant-numeric: tabular-nums; }
.vela-dsp-tf > button:hover { color: ${t.fg.bright}; border-color: ${t.fg.muted}; }
.vela-dsp-tf > button[aria-pressed='true'] { background: ${t.active}; border-color: transparent; color: ${t.fg.bright}; }
.vela-dsp-tf > button[data-here]::after { content: ''; position: absolute; top: 3px; inset-inline-end: 3px; width: 5px; height: 5px; border-radius: 50%; background: ${t.selected.bg}; }
.vela-dsp-grid { padding: 0; }
.vela-dsp-lv { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 14px; }
.vela-dsp-lv-c { display: flex; align-items: center; gap: 6px; min-width: 0; }
.vela-dsp-lv-c .vela-num:not([data-fill])[data-compact] { width: 76px; }
.vela-dsp-lv-c .vela-num input { height: 28px; }
.vela-dsp-lv-c[data-off] .vela-num input { color: ${t.fg.muted}; }
.vela-dsp-style { all: unset; box-sizing: border-box; cursor: pointer; flex: none; height: 28px; max-width: 150px; padding: 0 6px 0 10px; border-radius: ${t.radius.md}; border: 1px solid ${t.border.strong}; display: inline-flex; align-items: center; gap: 4px; color: ${t.fg}; font-size: 12px; }
.vela-dsp-style > span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-dsp-style:hover, .vela-dsp-style[aria-expanded='true'] { background: ${t.hover}; color: ${t.fg.bright}; }
.vela-dsp-menu { min-width: 220px; max-height: 320px; overflow-y: auto; padding: 4px; display: flex; flex-direction: column; gap: 1px; }
.vela-dsp-mi { all: unset; box-sizing: border-box; cursor: pointer; display: flex; align-items: center; gap: 8px; padding: 0 4px 0 8px; height: 30px; border-radius: 5px; color: inherit; }
.vela-dsp-mi:hover, .vela-dsp-mi:focus-visible { background: ${t.hover.strong}; }
.vela-dsp-mi[data-current] { color: ${t.fg.bright}; font-weight: 600; }
.vela-dsp-mi > .vela-dsp-mi-t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-dsp-mi-x { all: unset; cursor: pointer; flex: none; width: 24px; height: 24px; border-radius: ${t.radius.sm}; display: flex; align-items: center; justify-content: center; color: ${t.fg.muted}; }
.vela-dsp-mi-x:hover { background: ${t.hover}; color: ${t.danger}; }
.vela-dsp-msep { height: 1px; background: ${t.border}; margin: 4px 0; }
.vela-dsp-menu .vela-dsp-mi-x { visibility: hidden; }
.vela-dsp-menu .vela-dsp-mi:hover .vela-dsp-mi-x, .vela-dsp-menu .vela-dsp-mi:focus-visible .vela-dsp-mi-x { visibility: visible; }
.vela-dsp-tname { display: flex; flex-direction: column; gap: 6px; width: min(400px, 80vw); }
.vela-dsp-tname-l { font-size: 13px; color: ${t.fg.muted}; }
.vela-dsp-tname-f { position: relative; }
.vela-dsp-tname-list { position: absolute; inset-inline: 0; top: calc(100% + 2px); z-index: ${t.z.popover}; max-height: 180px; overflow-y: auto; padding: 4px; display: flex; flex-direction: column; gap: 1px; background: ${t.surface.overlay}; border: 1px solid ${t.border}; border-radius: ${t.radius.md}; box-shadow: ${t.shadow}; }
.vela-dsp-tname-list:where([hidden]) { display: none; }
.vela-dsp-tname-msg { font-size: 14px; line-height: 1.5; max-width: 380px; }
}`;
    if (!existing) document.head.appendChild(s);
}

/** The mutable bits one panel build shares with its controls. */
interface Build {
    /** The drawing as it is now (every edit replaces the instance). */
    live(): Drawing;
    /** Apply a settings patch and refresh whatever reads from the drawing. */
    edit(p: SettingsPatch): void;
    /** Register a refresher, run now and after every edit or chart change. */
    watch(fn: () => void): void;
    /** Rebuild every section (a control set changed shape). */
    rebuild(): void;
    actions: SettingsActions;
}

/**
 * The full settings panel for one drawing — every option its tool has, laid out the same way
 * for every tool. The schema-driven core (style, text, the tool's own options) is followed by
 * folds for the label, the anchor points and the timeframes the drawing shows on; tools with
 * richer data (levels, position sizing, a volume profile) add their own section. Options that
 * only matter in some state appear when they apply. Edits are live; Cancel puts the drawing
 * back as it was when the panel opened. A style menu in the header applies, previews and
 * saves named looks for the tool.
 *
 * Non-modal: the chart stays interactive behind it, so the drawing's points can still be
 * dragged while the panel is open.
 */
export class DrawingSettingsPanel {
    private ui: Dialog | null = null;
    private menu: Popover | null = null;
    /** The open line button's color, width and dash popover. */
    private linePop: Popover | null = null;
    private refresh: (() => void) | null = null;
    private theme: VelaTheme;
    /** Where the open panel mounted: the plot, or the shell's dialog host. */
    private mount: HTMLElement;

    constructor(
        private readonly host: HTMLElement,
        theme: VelaTheme,
        private readonly env: DrawingPanelEnv,
    ) {
        this.theme = theme;
        this.mount = host;
    }

    setTheme(theme: VelaTheme): void {
        this.theme = theme;
    }

    /** Display text in the chart's language. */
    private t(m: MessageLike, values?: Record<string, string | number>): string {
        return textOf(this.env.i18n?.() ?? null, m, values);
    }

    isOpen(): boolean {
        return this.ui != null;
    }

    /** The panel, or a kit popover (select list, color chip) portaled next to it. */
    contains(node: Node | null): boolean {
        if (node == null || !this.ui) return false;
        if (this.ui.contains(node)) return true;
        const pop = (node instanceof Element ? node : node.parentElement)?.closest('.vela-popover');
        return pop != null && this.mount !== this.host && this.mount.contains(pop);
    }

    /** Re-read the drawing after a change made outside the panel (a drag, an undo). */
    sync(): void {
        withKitTranslator(this.env.i18n?.(), () => this.refresh?.());
    }

    /** `anchor` is the drawing's box; `toolbar`, the quick toolbar's, which the panel opens beside. */
    open(drawing: Drawing, actions: SettingsActions, anchor: PopupAnchor | null, toolbar: PopupAnchor | null = null): void {
        // Kit controls built here (steppers, color pickers) speak the chart's language too.
        withKitTranslator(this.env.i18n?.(), () => this.build(drawing, actions, anchor, toolbar));
    }

    private build(drawing: Drawing, actions: SettingsActions, anchor: PopupAnchor | null, toolbar: PopupAnchor | null): void {
        this.close();
        ensureStyles();
        const mount = this.env.dialogHost?.() ?? this.host;
        if (mount !== this.host) {
            // The boxes are in plot pixels; the panel now lays out in the dialog host's.
            const m = mount.getBoundingClientRect();
            const h = this.host.getBoundingClientRect();
            const shift = (b: PopupAnchor | null): PopupAnchor | null => (b ? { ...b, x: b.x + h.left - m.left, y: b.y + h.top - m.top } : null);
            anchor = shift(anchor);
            toolbar = shift(toolbar);
        }
        this.mount = mount;
        const first = actions.resolve() ?? drawing;
        const snapshot: SerializedDrawing = clonePlain(first.serialize());
        const live = (): Drawing => actions.resolve() ?? first;
        const meta = getDrawingType(first.type);

        const scroll = document.createElement('div');
        scroll.className = 'vela-dsp-scroll';
        let tab: Tab = lastTab.get(first.type) ?? this.tabsOf(first)[0]!;
        let watchers: Array<() => void> = [];
        const runWatchers = (): void => {
            for (const fn of watchers) fn();
        };
        const build: Build = {
            live,
            edit: (p) => {
                actions.patch(p);
                runWatchers();
            },
            watch: (fn) => {
                watchers.push(fn);
                fn();
            },
            rebuild: () => {
                const available = this.tabsOf(live());
                for (const v of TABS) tabs.setHidden(v, !available.includes(v));
                if (!available.includes(tab)) tab = available[0]!;
                tabs.setValue(tab);
                const top = scroll.scrollTop;
                watchers = [];
                const next = this.sections(build, tab);
                disposeWithin(scroll);
                scroll.replaceChildren(...next);
                scroll.scrollTop = top;
                styleBtn.refresh();
            },
            actions,
        };
        const tabs = createTabs({
            variant: 'line',
            className: 'vela-dsp-tabs',
            defaultValue: tab,
            items: TABS.map((v) => ({ value: v, label: this.t(TAB_LABEL[v]) })),
            onValueChange: (v) => {
                tab = v as Tab;
                lastTab.set(first.type, tab);
                scroll.scrollTop = 0;
                build.rebuild();
            },
        });
        const styleBtn = this.styleMenuButton(build);

        const cancel = (): void => {
            actions.preview?.(null);
            actions.restore?.(snapshot);
            this.close();
        };
        const ui = new Dialog({
            host: mount,
            title: meta?.label ?? this.t(TEXT.settings),
            modal: false,
            contained: true,
            align: 'center',
            draggable: true,
            flush: true,
            className: 'vela-dsp',
            closeOnEscape: false,
            footer: (foot) => {
                const spacer = document.createElement('span');
                spacer.className = 'vela-dsp-spacer';
                foot.append(styleBtn.el, spacer, button(this.t(TEXT.cancel), false, cancel), button(this.t(TEXT.ok), true, () => this.close()));
            },
            onOpenChange: (open) => {
                if (!open) this.close();
            },
        });
        applyChromeTokens(ui.panel, this.theme);
        ui.backdrop.classList.add('vela-dsp-pass');
        ui.positioner.classList.add('vela-dsp-pass');
        // Without the toolbar to hang off: the side of the chart away from the drawing.
        const hostW = mount.clientWidth;
        const leftHalf = anchor != null && hostW > 0 && anchor.x + anchor.w / 2 < hostW / 2;
        ui.positioner.style.justifyContent = leftHalf ? 'flex-end' : 'flex-start';
        ui.positioner.style.padding = '0 12px';

        ui.body.append(tabs.el, scroll);
        ui.panel.addEventListener('keydown', (e) => {
            if (e.key === 'Escape') {
                e.preventDefault();
                if (this.menu) this.menu.hide();
                else cancel();
            }
        });
        this.ui = ui;
        this.refresh = () => {
            if (!actions.resolve()) {
                this.close(); // the drawing went away (deleted, undone)
                return;
            }
            runWatchers();
            styleBtn.refresh();
        };
        build.rebuild();
        ui.show();
        if (toolbar) this.placeBeside(ui, toolbar, anchor);
    }

    /** Hang the panel off the quick toolbar, like a menu from its gear: on the toolbar's side away
     *  from the drawing when it fits there, else the side with more room (it scrolls inside), its
     *  left edge in line with the toolbar's. Opening folds grow it away from the toolbar. On the
     *  mobile layout the panel fills the shell instead. */
    private placeBeside(ui: Dialog, bar: PopupAnchor, drawing: PopupAnchor | null): void {
        if (ui.positioner.closest('[data-layout="mobile"]')) return;
        const W = this.mount.clientWidth;
        const H = this.mount.clientHeight;
        if (W === 0 || H === 0) return;
        const p = ui.panel;
        const gap = 8;
        const edge = 12;
        ui.positioner.style.padding = '0';
        p.style.position = 'absolute';
        p.style.margin = '0';
        // The dialog shows itself a tick after `show()`; lay its layer out now to measure the panel.
        const shown = ui.positioner.style.display;
        ui.positioner.style.display = '';
        const w = p.offsetWidth;
        const h = p.offsetHeight;
        ui.positioner.style.display = shown;

        const room = { above: bar.y - gap - edge, below: H - (bar.y + bar.h) - gap - edge };
        const awayAbove = drawing != null && drawing.y + drawing.h / 2 > bar.y + bar.h / 2;
        const order: Array<'above' | 'below'> = awayAbove ? ['above', 'below'] : ['below', 'above'];
        const side = order.find((s) => room[s] >= h) ?? (room.above > room.below ? 'above' : 'below');
        p.style.left = `${Math.max(4, Math.min(bar.x, W - w - 4))}px`; // the toolbar's own side margin
        if (room[side] < MIN_ROOM) {
            // Too little room either side (a short chart): over the toolbar, kept in view.
            p.style.top = `${Math.max(edge, Math.min(bar.y, H - h - edge))}px`;
            return;
        }
        p.style.maxHeight = `${room[side]}px`;
        if (side === 'below') p.style.top = `${bar.y + bar.h + gap}px`;
        else p.style.bottom = `${H - bar.y + gap}px`;
    }

    close(): void {
        this.menu?.hide();
        this.menu = null;
        this.linePop?.hide();
        this.linePop = null;
        this.refresh = null;
        const ui = this.ui;
        this.ui = null;
        ui?.destroy();
    }

    destroy(): void {
        this.close();
    }

    // ── sections ──

    /** Which tabs the drawing has: Inputs first for a tool that computes from numbers (a
     *  position, a volume profile), Style always, Text for a shape with an optional label,
     *  Coordinates while its points can be edited, Visibility always. */
    private tabsOf(d: Drawing): Tab[] {
        const schema = d.schema();
        const out: Tab[] = hasInputs(d) ? ['inputs', 'style'] : ['style'];
        if (!schema.textIsContent && schema.fields.some((f) => f.path.startsWith('text.'))) out.push('text');
        if (pointIndices(d).length) out.push('coordinates');
        out.push('visibility');
        return out;
    }

    /** The sections of one tab. */
    private sections(b: Build, tab: Tab): HTMLElement[] {
        const d = b.live();
        const schema = d.schema();
        const fields = schema.fields;
        const has = (path: string): boolean => fields.some((f) => f.path === path);
        if (tab === 'text') return [this.textFold(b, has)];
        if (tab === 'coordinates') return [this.pointsFold(b, d)].filter((e): e is HTMLElement => e != null);
        if (tab === 'visibility') return [this.showOnFold(b)];
        if (tab === 'inputs') {
            if (d instanceof PositionTool) return [this.richBlock((grid) => buildPositionInputs(grid, d, b.actions, this.theme, (m, v) => this.t(m, v)))];
            return [this.optionsBlock(b, fields.filter((f) => f.group === 'behavior'), d)].filter((e): e is HTMLElement => e != null);
        }
        const out: HTMLElement[] = [];
        if (schema.textIsContent && has('text.value')) out.push(this.textContentBlock(b, has));
        const style = this.styleBlock(b, fields, has);
        if (style) out.push(style);
        if (d.editableLevels()) out.push(this.levelsBlock(b));
        // What the Inputs tab holds stays off the look.
        const own = this.optionsBlock(b, hasInputs(d) ? fields.filter((f) => f.group !== 'behavior') : fields, d);
        if (own) out.push(own);
        return out;
    }

    /** Line, width, dash, ends and fill — the look every stroked tool shares. */
    private styleBlock(b: Build, fields: readonly SettingsField[], has: (p: string) => boolean): HTMLElement | null {
        const rows: HTMLElement[] = [];
        if (has('style.lineColor') || has('style.lineWidth') || has('style.lineStyle')) {
            const wf = fields.find((f) => f.path === 'style.lineWidth');
            const line = this.lineButton(b, this.t(TEXT.line), {
                color: has('style.lineColor') ? 'style.lineColor' : undefined,
                width: wf,
                style: has('style.lineStyle') ? 'style.lineStyle' : undefined,
            });
            // A line's arrowheads sit beside its look, as its two ends.
            const ends: HTMLElement[] = [];
            if (has('style.arrowLeft')) ends.push(this.endToggle(b, this.t(TEXT.startArrow), 'style.arrowLeft', true));
            if (has('style.arrowRight')) ends.push(this.endToggle(b, has('style.arrowLeft') ? this.t(TEXT.endArrow) : this.t(TEXT.arrow), 'style.arrowRight', false));
            const group = document.createElement('div');
            group.className = 'vela-dsp-ends';
            group.append(...ends);
            rows.push(row(this.t(TEXT.line), line, ...(ends.length ? [group] : [])));
        }
        if (has('style.extendLeft') && has('style.extendRight')) {
            const read = (): string => {
                const { extendLeft: l, extendRight: r } = b.live().style;
                return l && r ? 'both' : l ? 'left' : r ? 'right' : 'none';
            };
            const sel = buildFieldControl({
                kind: 'select',
                options: [
                    { value: 'none', label: this.t(TEXT.dontExtend) },
                    { value: 'left', label: this.t(TEXT.extendLeft) },
                    { value: 'right', label: this.t(TEXT.extendRight) },
                    { value: 'both', label: this.t(TEXT.extendBothWays) },
                ],
                value: read(),
                fill: true,
                theme: this.theme,
                title: this.t(TEXT.extend),
                onChange: (v) => b.edit({ 'style.extendLeft': v === 'left' || v === 'both', 'style.extendRight': v === 'right' || v === 'both' }),
            });
            b.watch(() => sel.setValue?.(read()));
            rows.push(row(this.t(TEXT.extend), sel.el));
        }
        if (has('style.fillColor')) {
            rows.push(row(this.t(TEXT.fill), this.swatch(b, this.t(TEXT.fill), () => effectiveFillColor(b.live(), this.theme) ?? b.live().style.fillColor ?? DEFAULT_DRAWING_COLOR, 'style.fillColor')));
        }
        // A computed label (no typed words) keeps its text styling with the look.
        if (!has('text.value') && has('text.color')) rows.push(row(this.t(TEXT.text), ...this.textStyling(b, has)));
        return rows.length ? block(null, ...rows) : null;
    }

    /** The tool's own options — every schema field the shared look and the rich sections
     *  don't cover, each as the control its kind calls for. */
    private optionsBlock(b: Build, fields: readonly SettingsField[], d: Drawing): HTMLElement | null {
        const skip = (f: SettingsField): boolean =>
            f.path.startsWith('style.') ||
            f.path.startsWith('text.') ||
            f.path.startsWith('stats.') ||
            (d.editableLevels() != null && LEVEL_PATHS.has(f.path));
        const rows: HTMLElement[] = [];
        if (d instanceof PositionTool && fields.some((f) => f.path.startsWith('stats.'))) rows.push(row(this.t(TEXT.stats), this.statsButton(b)));
        const own = fields.filter((f) => !skip(f));
        for (let i = 0; i < own.length; i += 1) {
            const f = own[i]!;
            const next = own[i + 1];
            // "Upper line color" + "Upper line style" read as one "Upper line" row, and an upper /
            // lower color pair ("Upper band color", "Lower band color") as one "Bands" row.
            // A switch whose color + style pair is named after it ("Middle line") shares their row.
            const after = own[i + 2];
            // A width between the color and the style joins the same row.
            const width = after?.kind === 'lineWidth' ? after : null;
            const styleField = width ? own[i + 3] : after;
            if (f.kind === 'boolean' && next && this.pairLabel(next, styleField) === this.t(f.label)) {
                const line = this.lineButton(b, this.t(f.label), { color: next.path, width: width ?? undefined, style: styleField!.path, fallback: this.ink });
                rows.push(this.toggleRow(b, f, line));
                i += width ? 3 : 2;
                continue;
            }
            const base = this.pairLabel(f, next);
            if (base) {
                // A color and its dash are one line; an upper and a lower color stay two swatches.
                if (next!.kind === 'lineStyle') rows.push(row(base, this.lineButton(b, base, { color: f.path, style: next!.path, fallback: this.ink })));
                else {
                    const upper = this.fieldControl(b, f);
                    const lower = this.fieldControl(b, next!);
                    if (upper && lower) rows.push(row(base, upper, lower));
                }
                i += 1;
                continue;
            }
            const ctrl = f.kind === 'boolean' ? null : this.fieldControl(b, f);
            if (f.kind !== 'boolean' && !ctrl) continue;
            const r = ctrl ? row(this.t(f.label), ctrl) : this.toggleRow(b, f);
            // An option that matters only in some modes comes and goes with them.
            const cond = f.when;
            if (cond) b.watch(() => (r.hidden = !cond.in.includes(readPath(b.live(), cond.path))));
            rows.push(r);
        }
        // Level numbers and their labels have their own sizes (fib-family tools).
        const props = d.serialize().props ?? {};
        const sizes = TEXT_SIZE_OPTIONS.map((o) => ({ value: o.value, html: this.t(o.label) }));
        if ('numbersSize' in props) rows.push(row(this.t(TEXT.numbers), this.seg(b, this.t(TEXT.numbersSize), sizes, () => (b.live().serialize().props?.numbersSize as string) ?? 'small', (v) => b.edit({ numbersSize: v }), true)));
        if ('labelsSize' in props) rows.push(row(this.t(TEXT.labels), this.seg(b, this.t(TEXT.labelsSize), sizes, () => (b.live().serialize().props?.labelsSize as string) ?? 'normal', (v) => b.edit({ labelsSize: v }), true)));
        return rows.length ? block(null, ...rows) : null;
    }

    /** The label of the one row a field shares with the next: a color and its line style, or
     *  an upper and a lower color. A field declares it (`rowLabel`); plain English labels
     *  from older schemas still pair by their wording. Null when the two keep their own rows. */
    private pairLabel(f: SettingsField, next: SettingsField | undefined): string | null {
        if (f.kind !== 'color' || (next?.kind !== 'lineStyle' && next?.kind !== 'color')) return null;
        if (f.rowLabel) return this.t(f.rowLabel);
        if (typeof f.label !== 'string' || typeof next.label !== 'string') return null;
        return next.kind === 'lineStyle' ? pairBase(f.label, next.label) : upperLowerBase(f.label, next.label);
    }

    private fieldControl(b: Build, f: SettingsField): HTMLElement | null {
        const read = (): unknown => readPath(b.live(), f.path);
        switch (f.kind) {
            case 'color':
                return this.swatch(b, this.t(f.label), () => (read() as string | undefined) || DEFAULT_DRAWING_COLOR, f.path);
            case 'lineWidth':
                return this.seg(b, this.t(f.label), [1, 2, 3, 4].map((w) => ({ value: w, html: widthIcon(w), title: `${w}px` })), () => Number(read() ?? 1), (v) => b.edit({ [f.path]: v }));
            case 'lineStyle':
                return this.seg(b, this.t(f.label), LINE_STYLE_OPTIONS.map((o) => ({ value: o.value, html: dashIcon(o.value), title: this.t(o.label) })), () => read() as string, (v) => b.edit({ [f.path]: v }));
            case 'boolean':
                return this.switch(b, () => read() !== false && read() != null, (v) => b.edit({ [f.path]: v }));
            case 'number':
            case 'opacity':
                return this.number(b, this.t(f.label), () => Number(read() ?? 0), f.path, f);
            case 'select': {
                // Only timeframes below the chart's own make sense for a lower-timeframe inset.
                const choices = f.path === 'magnifier.timeframe' ? magnifierTimeframesBelow(this.env.chartBarMs()) : (f.options ?? []);
                if (choices.length === 0) return null;
                const options = choices.map((o) => ({ value: o.value, label: this.t(o.label) }));
                const sel = buildFieldControl({ kind: 'select', options, value: String(read() ?? options[0]!.value), fill: false, theme: this.theme, onChange: (v) => b.edit({ [f.path]: v }) });
                b.watch(() => sel.setValue?.(String(read() ?? '')));
                return sel.el;
            }
            case 'text': {
                const tf = buildFieldControl({ kind: 'text', value: String(read() ?? ''), fill: true, onChange: (v) => b.edit({ [f.path]: v }) });
                return tf.el;
            }
            default:
                return null;
        }
    }

    /** A levelled tool's levels: every level in a two-column grid (on/off, ratio, color) — the
     *  ones that are off stay listed, ready to switch on. A retracement leads with its ready-made
     *  sets; the horizontal fibs follow with how their level text and fill show. */
    private levelsBlock(b: Build): HTMLElement {
        const d = b.live();
        const rows: HTMLElement[] = [];
        const grid = document.createElement('div');
        grid.className = 'vela-dsp-lv';
        const key = (): string => JSON.stringify(b.live().editableLevels() ?? []);
        let last = '';
        // A level edited here is already shown — only a change from elsewhere (a preset, an
        // undo) rebuilds the grid, and never under the field being typed in. The edit refreshes
        // the watchers synchronously, so it is flagged rather than recognized by its result.
        let editing = false;
        const mine = (p: SettingsPatch): void => {
            editing = true;
            try {
                b.edit(p);
            } finally {
                editing = false;
            }
            last = key();
        };
        const fill = (): void => {
            last = key();
            disposeWithin(grid);
            grid.replaceChildren();
            const free = b.live() instanceof FibLevels; // horizontal levels may sit at or beyond either anchor
            (b.live().editableLevels() ?? []).forEach((lv, i) => {
                const cell = document.createElement('div');
                cell.className = 'vela-dsp-lv-c';
                cell.toggleAttribute('data-off', !lv.enabled);
                const on = buildFieldControl({
                    kind: 'switch',
                    checked: lv.enabled,
                    onChange: (v) => {
                        cell.toggleAttribute('data-off', !v);
                        mine({ [`levels.${i}.enabled`]: v });
                    },
                });
                let ratio = lv.ratio;
                const num = buildFieldControl({
                    kind: 'number',
                    value: lv.ratio,
                    min: free ? undefined : 0,
                    step: 0.01,
                    compact: true,
                    fill: false,
                    commit: 'blur',
                    title: this.t(TEXT.level, { n: i + 1 }),
                    onChange: (n) => {
                        if (!Number.isFinite(n) || (!free && n <= 0)) {
                            num.setValue?.(ratio);
                            return;
                        }
                        ratio = n;
                        mine({ [`levels.${i}.ratio`]: n });
                    },
                });
                let color = lv.color;
                const swatch = buildFieldControl({
                    kind: 'color',
                    theme: this.theme,
                    title: this.t(TEXT.levelColor, { n: i + 1 }),
                    get: () => color,
                    onChange: (v) => {
                        color = v;
                        mine({ [`levels.${i}.color`]: v });
                    },
                });
                cell.append(on.el, num.el, swatch.el);
                grid.appendChild(cell);
            });
        };
        b.watch(() => {
            if (!editing && key() !== last && !grid.contains(document.activeElement)) fill();
        });

        if (d instanceof FibRetracement) {
            rows.push(
                this.seg(
                    b,
                    this.t(TEXT.levelSet),
                    FIB_PRESETS.map((p) => ({ value: p.key, html: this.t(p.label) })),
                    () => {
                        const f = b.live() as FibRetracement;
                        return matchFibPreset(f.levels, f.reverse) ?? undefined;
                    },
                    (k) => {
                        const preset = FIB_PRESETS.find((p) => p.key === k)!;
                        b.edit({ levels: clonePlain(preset.levels), reverse: preset.reverse });
                    },
                    true,
                ),
            );
        }
        if (d instanceof MachFigure) rows.push(row(this.t(TEXT.ratios), this.switch(b, () => (b.live() as MachFigure).showRatios !== false, (v) => b.edit({ showRatios: v }))));
        rows.push(grid);
        if (d instanceof FibLevels) {
            const fib = (): FibLevels => b.live() as FibLevels;
            const flags = [
                this.chip(b, this.t(TEXT.ratios), () => fib().showRatios, (on) => b.edit({ showRatios: on })),
                this.chip(b, this.t(TEXT.prices), () => fib().showPrices, (on) => b.edit({ showPrices: on })),
                this.chip(b, this.t(TEXT.background), () => fib().background, (on) => b.edit({ background: on })),
            ];
            if (d instanceof FibRetracement) flags.push(this.chip(b, this.t(TEXT.reverse), () => (b.live() as FibRetracement).reverse, (on) => b.edit({ reverse: on })));
            rows.push(row(this.t(TEXT.show), chips(...flags)));
            rows.push(
                row(
                    this.t(TEXT.labelSide),
                    this.seg(b, this.t(TEXT.labelSide), [
                        { value: 'left', html: this.t(TEXT.left) },
                        { value: 'right', html: this.t(TEXT.right) },
                    ], () => fib().labelSide, (v) => b.edit({ labelSide: v })),
                ),
            );
            if (d instanceof FibRetracement) {
                rows.push(row(this.t(TEXT.fibLogScale), this.switch(
                    b,
                    () => (b.live() as FibRetracement).logScale,
                    (value) => b.edit({ logScale: value }),
                )));
            }
        }
        return block(this.t(TEXT.levels), ...rows);
    }

    /** A rich per-type section on the shared field grid. */
    private richBlock(fill: (grid: HTMLElement) => void): HTMLElement {
        const grid = fieldGrid({ variant: 'inputs' });
        grid.classList.add('vela-dsp-grid');
        fill(grid);
        return block(null, grid);
    }

    /** A note, a callout, a text label: the words lead the panel. */
    private textContentBlock(b: Build, has: (p: string) => boolean): HTMLElement {
        return block(null, bare(...this.textStyling(b, has)), this.textArea(b, this.t(TEXT.text), 3));
    }

    /** A shape's optional label: folded to one line saying what it reads. */
    private textFold(b: Build, has: (p: string) => boolean): HTMLElement {
        const type = b.live().type;
        const words = (): string => b.live().text?.value?.trim() ?? '';
        return this.fold(() => {
            // The look leads, the words follow, and where they sit closes the tab.
            const rows: HTMLElement[] = [bare(...this.textStyling(b, has))];
            if (has('text.value')) rows.push(this.textArea(b, this.t(TEXT.addALabel), 1));
            if (has('text.hAlign') && has('text.value')) {
                const select = (title: string, options: Array<{ value: string; label: string }>, read: () => string, path: string): HTMLElement => {
                    const sel = buildFieldControl({ kind: 'select', options, value: read(), fill: true, theme: this.theme, title, onChange: (v) => b.edit({ [path]: v }) });
                    b.watch(() => sel.setValue?.(read()));
                    return sel.el;
                };
                // On a line the two run along it and across it; on a box they pick over it, inside it or under it.
                const align = row(
                    this.t(TEXT.alignment),
                    select(this.t(TEXT.verticalAlignment), [
                        { value: 'top', label: this.t(TEXT.alignTop) },
                        // A box's top and bottom sit outside it, so its middle reads as inside.
                        { value: 'center', label: this.t(type === 'box' ? TEXT.alignInside : TEXT.alignMiddle) },
                        { value: 'bottom', label: this.t(TEXT.alignBottom) },
                    ], () => textAlignOf(b.live().text, type).v, 'text.vAlign'),
                    select(this.t(TEXT.horizontalAlignment), [
                        { value: 'left', label: this.t(TEXT.alignLeft) },
                        { value: 'center', label: this.t(TEXT.alignCenter) },
                        { value: 'right', label: this.t(TEXT.alignRight) },
                    ], () => textAlignOf(b.live().text, type).h, 'text.hAlign'),
                );
                // Where the label sits only matters once there is one.
                b.watch(() => (align.hidden = words() === ''));
                rows.push(align);
            }
            return rows;
        });
    }

    private textArea(b: Build, placeholder: string, rows: number): HTMLElement {
        const ta = new TextArea({
            value: b.live().text?.value ?? '',
            rows,
            size: 'sm',
            autoGrow: true,
            maxLines: 6,
            placeholder,
            onChange: (v) => b.edit({ 'text.value': v }),
        });
        ta.input.addEventListener('keydown', (e) => {
            if (e.key !== 'Escape') e.stopPropagation(); // typing never reaches chart shortcuts
        });
        b.watch(() => {
            const v = b.live().text?.value ?? '';
            if (document.activeElement !== ta.input && ta.input.value !== v) ta.input.value = v;
        });
        ta.el.style.width = '100%';
        return ta.el;
    }

    private textStyling(b: Build, has: (p: string) => boolean): HTMLElement[] {
        const out: HTMLElement[] = [];
        if (has('text.color')) out.push(this.swatch(b, this.t(TEXT.textColor), () => b.live().text?.color || this.theme.textColor, 'text.color'));
        if (has('text.size')) {
            const sizes = b.live().schema().fields.find((f) => f.path === 'text.size')?.options ?? TEXT_SIZE_OPTIONS;
            const sizeValue = (): string => {
                const size = b.live().text?.size ?? 'normal';
                return size === 'normal' && sizes.some((o) => o.value === '14') ? '14' : size;
            };
            const sel = buildFieldControl({
                kind: 'select',
                options: sizes.map((o) => ({ value: o.value, label: this.t(o.label) })),
                value: sizeValue(),
                fill: false,
                theme: this.theme,
                onChange: (v) => b.edit({ 'text.size': v }),
            });
            b.watch(() => sel.setValue?.(sizeValue()));
            out.push(sel.el);
        }
        const flags: HTMLElement[] = [];
        if (has('text.bold')) flags.push(this.chip(b, 'B', () => !!b.live().text?.bold, (on) => b.edit({ 'text.bold': on }), this.t(TEXT.bold)));
        if (has('text.italic')) flags.push(this.chip(b, 'I', () => !!b.live().text?.italic, (on) => b.edit({ 'text.italic': on }), this.t(TEXT.italic)));
        if (flags.length) out.push(chips(...flags));
        return out;
    }

    /** Each anchor's price (editable) and time. */
    private pointsFold(b: Build, d: Drawing): HTMLElement | null {
        const shown = pointIndices(d);
        if (shown.length === 0) return null;
        const free = (i: number): string => pointFree(d, i);
        // Shown to the symbol's price increment (or a sensible precision for the price's size).
        const shownPrice = (n: number): number => {
            const dec = this.env.priceDecimals() ?? Math.max(2, valueDecimals(n));
            return Number(n.toFixed(Math.min(dec, 10)));
        };
        return this.fold(() =>
            shown.map((i, n) => {
                const key = shown.length === 1 ? this.t(free(i) === 'x' ? TEXT.pointTime : TEXT.pointPrice) : String.fromCharCode(65 + n);
                const line = document.createElement('div');
                line.className = 'vela-dsp-pt';
                const k = document.createElement('span');
                k.className = 'vela-dsp-pt-k';
                k.textContent = key;
                line.appendChild(k);
                if (free(i) !== 'x') {
                    const ni = buildFieldControl({
                        kind: 'number',
                        value: shownPrice(d.anchors[i]!.price),
                        fill: true,
                        commit: 'blur',
                        title: this.t(TEXT.pointPriceTitle, { point: key }),
                        onChange: (v) => b.edit({ [`anchors.${i}.price`]: v }),
                    });
                    const input = ni.el.querySelector('input');
                    b.watch(() => {
                        if (document.activeElement !== input) ni.setValue?.(shownPrice(b.live().anchors[i]?.price ?? 0));
                    });
                    line.appendChild(ni.el);
                } else {
                    line.appendChild(document.createElement('span'));
                }
                const t = document.createElement('span');
                t.className = 'vela-dsp-pt-t';
                b.watch(() => {
                    const time = b.live().anchors[i]?.time;
                    t.textContent = time != null ? formatTimeStamp(time, this.env.timeZone(), this.env.chartBarMs()) : '';
                });
                line.appendChild(t);
                return line;
            }),
        );
    }

    /** The timeframes the drawing shows on: one line while it's every timeframe, the band
     *  picker only once the user goes custom. */
    private showOnFold(b: Build): HTMLElement {
        const bands = (): readonly string[] | undefined => b.live().showOn;
        // Read from the drawing on every refresh, so an undo or a change elsewhere shows; "Custom"
        // sticks only while it was picked here and the drawing is still limited.
        let pickedCustom = false;
        const mode = (): ShowMode => (pickedCustom && bands() ? 'custom' : modeOf(bands()));
        const here = timeframeBandOf(this.env.chartBarMs());
        return this.fold(() => {
            const set = (next: string[] | undefined): void => b.edit({ showOn: next });
            const pick = this.seg(
                b,
                this.t(TEXT.showOn),
                [
                    { value: 'all', html: this.t(TEXT.all) },
                    { value: 'intraday', html: this.t(TEXT.intraday) },
                    { value: 'higher', html: this.t(TEXT.n1HAndUp) },
                    { value: 'custom', html: this.t(TEXT.custom) },
                ],
                mode,
                (v) => {
                    pickedCustom = v === 'custom';
                    if (v === 'all') set(undefined);
                    else if (v === 'intraday') set([...INTRADAY]);
                    else if (v === 'higher') set([...HIGHER]);
                    else set([...(bands() ?? TIMEFRAME_BANDS.map((t) => t.key))]); // start from what shows now
                },
                true,
            );
            const grid = document.createElement('div');
            grid.className = 'vela-dsp-tf';
            for (const band of TIMEFRAME_BANDS) {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.textContent = this.t(band.label);
                if (band.key === here) {
                    btn.dataset.here = '';
                    btn.title = this.t(TEXT.chartTimeframe);
                }
                btn.addEventListener('click', () => {
                    const cur = new Set(bands() ?? []);
                    if (cur.has(band.key)) cur.delete(band.key);
                    else cur.add(band.key);
                    set(TIMEFRAME_BANDS.map((t) => t.key).filter((k) => cur.has(k)));
                });
                b.watch(() => btn.setAttribute('aria-pressed', String(bands()?.includes(band.key) ?? true)));
                grid.appendChild(btn);
            }
            const note = document.createElement('div');
            note.className = 'vela-dsp-note';
            b.watch(() => {
                grid.hidden = mode() !== 'custom';
                const s = bands();
                const hidden = s != null && here != null && !s.includes(here);
                note.hidden = !hidden;
                note.textContent = s?.length === 0 ? this.t(TEXT.hiddenOnEveryTimeframe) : this.t(TEXT.hiddenOnThisTimeframe);
            });
            return [pick, grid, note];
        });
    }

    // ── the style menu ──

    /** The header's style menu: the tool's ready-made and saved looks (hover to preview, click
     *  to apply), saving the current look, and going back to the tool's defaults. */
    private styleMenuButton(b: Build): { el: HTMLElement; refresh(): void } {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'vela-dsp-style';
        btn.setAttribute('aria-haspopup', 'menu');
        btn.setAttribute('aria-expanded', 'false');
        const label = document.createElement('span');
        const chev = document.createElement('span');
        chev.style.display = 'flex';
        chev.innerHTML = CHEVRON_DOWN;
        btn.append(label, chev);
        const all = (): DrawingToolTemplate[] => [...builtinToolTemplates(b.live().type), ...(b.actions.templates?.() ?? [])];
        const refresh = (): void => {
            const match = all().filter((t) => matchesTemplate(b.live(), t.settings)).pop();
            label.textContent = this.t(TEXT.template);
            btn.title = match ? this.t(TEXT.styleTitle, { name: this.templateName(match) }) : this.t(TEXT.styles);
        };
        btn.addEventListener('pointerdown', (e) => e.stopPropagation());
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (this.menu) {
                this.menu.hide();
                return;
            }
            this.openStyleMenu(btn, b, refresh);
        });
        refresh();
        return { el: btn, refresh };
    }

    /** The style menu for a trigger outside the panel (the quick toolbar's styles button), floated
     *  in `host`; a second press closes it. `applied` runs after a style or a reset changed the drawing. */
    toggleStyleMenu(anchor: HTMLElement, live: () => Drawing, actions: SettingsActions, host: HTMLElement, applied: () => void): void {
        if (this.menu) {
            this.menu.hide();
            return;
        }
        this.openStyleMenu(anchor, { live, actions, rebuild: applied }, () => undefined, host, 'start');
    }

    private openStyleMenu(anchor: HTMLElement, b: Pick<Build, 'live' | 'actions' | 'rebuild'>, refresh: () => void, host: HTMLElement = this.host, align: 'start' | 'end' = 'end'): void {
        closeOpenPopovers();
        // The quick toolbar opens this menu before any settings panel has put the styles in.
        ensureStyles();
        const t = this.theme;
        const pop = new Popover({
            trigger: anchor,
            host,
            theme: t,
            position: 'absolute',
            collisionBoundary: host,
            boundaryInset: 4,
            viewportInset: 0,
            sideOffset: 6,
            align,
            zIndex: 6000,
            onClose: () => {
                b.actions.preview?.(null);
                anchor.setAttribute('aria-expanded', 'false');
                if (this.menu === pop) this.menu = null;
            },
        });
        const el = pop.el;
        el.classList.add('vela-dsp-menu');
        el.setAttribute('role', 'menu');
        el.style.cssText += `background:${t.background};border:1px solid var(--vela-border);border-radius:var(--vela-radius-lg);box-shadow:var(--vela-shadow);color:${t.textColor};font:13px ${t.fontFamily};pointer-events:auto;`;
        applyChromeTokens(el, t);

        const fill = (): void => {
            el.replaceChildren();
            const action = (label: MessageLike, run: () => void): HTMLElement => {
                const row = document.createElement('button');
                row.type = 'button';
                row.className = 'vela-dsp-mi';
                row.setAttribute('role', 'menuitem');
                row.appendChild(menuText(this.t(label)));
                row.addEventListener('click', (e) => {
                    e.stopPropagation();
                    run();
                });
                return row;
            };
            const builtins = builtinToolTemplates(b.live().type);
            const saved = b.actions.templates?.() ?? [];
            const item = (tpl: DrawingToolTemplate, removable: boolean): HTMLElement => {
                const row = document.createElement('button');
                row.type = 'button';
                row.className = 'vela-dsp-mi';
                row.setAttribute('role', 'menuitem');
                if (matchesTemplate(b.live(), tpl.settings)) row.dataset.current = '';
                const name = document.createElement('span');
                name.className = 'vela-dsp-mi-t';
                name.textContent = this.templateName(tpl);
                row.append(name);
                if (removable) {
                    const x = document.createElement('span');
                    x.className = 'vela-dsp-mi-x';
                    x.setAttribute('role', 'button');
                    x.setAttribute('aria-label', this.t(TEXT.deleteStyle, { name: this.templateName(tpl) }));
                    x.innerHTML = CROSS;
                    x.addEventListener('click', (e) => {
                        e.stopPropagation();
                        b.actions.preview?.(null);
                        b.actions.removeTemplate?.(tpl.name);
                        fill();
                        refresh();
                    });
                    row.appendChild(x);
                }
                row.addEventListener('pointerenter', () => b.actions.preview?.(tpl.settings));
                row.addEventListener('pointerleave', () => b.actions.preview?.(null));
                row.addEventListener('click', () => {
                    b.actions.preview?.(null);
                    b.actions.applyToolSettings?.(tpl.settings);
                    pop.hide();
                    b.rebuild();
                });
                return row;
            };
            const save = b.actions.saveTemplate;
            if (save) {
                el.appendChild(
                    action(TEXT.saveTemplateAs, () => {
                        pop.hide();
                        this.askTemplateName(host, saved.map((tpl) => tpl.name), (name) => {
                            save(name);
                            refresh();
                        });
                    }),
                );
            }
            el.appendChild(
                action(TEXT.applyDefaultTemplate, () => {
                    b.actions.resetSettings();
                    pop.hide();
                    b.rebuild();
                }),
            );
            if (builtins.length || saved.length) el.appendChild(separator());
            for (const tpl of builtins) el.appendChild(item(tpl, false));
            for (const tpl of saved) el.appendChild(item(tpl, true));
        };
        fill();
        anchor.setAttribute('aria-expanded', 'true');
        this.menu = pop;
        pop.show();
    }

    /** A style's name as the menu shows it: a built-in reads translated, a saved one as typed. */
    private templateName(tpl: DrawingToolTemplate): string {
        return tpl.label ? this.t(tpl.label) : tpl.name;
    }

    /**
     * Ask for a template's name in a modal: the saved names a typed text matches drop down under
     * the field, Save stays off while the name is blank, and a name already saved asks first
     * whether to replace that template.
     */
    private askTemplateName(host: HTMLElement, existing: readonly string[], onSave: (name: string) => void): void {
        ensureStyles();
        const doc = host.ownerDocument;
        const body = doc.createElement('div');
        body.className = 'vela-dsp-tname';
        const label = doc.createElement('label');
        label.className = 'vela-dsp-tname-l';
        label.textContent = this.t(TEXT.newTemplateName);
        const wrap = doc.createElement('div');
        wrap.className = 'vela-dsp-tname-f';
        const field = createInput({ fill: true });
        const input = field.input;
        input.maxLength = 60;
        input.autocomplete = 'off';
        input.id = `vela-dsp-tname-${Math.random().toString(36).slice(2)}`;
        label.htmlFor = input.id;
        const list = doc.createElement('div');
        list.className = 'vela-dsp-tname-list vela-dsp-menu';
        list.setAttribute('role', 'listbox');
        list.hidden = true;
        wrap.append(field.el, list);
        body.append(label, wrap);

        const suggest = (): void => {
            const q = input.value.trim().toLowerCase();
            const hits = q ? existing.filter((n) => n.toLowerCase().includes(q)) : [];
            list.replaceChildren(
                ...hits.map((name) => {
                    const row = doc.createElement('button');
                    row.type = 'button';
                    row.className = 'vela-dsp-mi';
                    row.setAttribute('role', 'option');
                    row.appendChild(menuText(name));
                    // Before the field's blur, which would hide the list under the pointer.
                    row.addEventListener('pointerdown', (e) => e.preventDefault());
                    row.addEventListener('click', () => {
                        input.value = name;
                        sync();
                        input.focus();
                    });
                    return row;
                }),
            );
            list.hidden = hits.length === 0;
        };
        const submit = (): void => {
            const name = input.value.trim();
            if (!name) return;
            const done = (): void => {
                dialog.hide();
                onSave(name);
            };
            if (!existing.includes(name)) return done();
            // The question takes the name dialog's place; No brings it back.
            dialog.panel.style.visibility = 'hidden';
            this.confirmReplace(host, name, done, () => {
                dialog.panel.style.visibility = '';
                input.focus();
            });
        };
        const saveBtn = button(this.t(TEXT.save), true, submit);
        const sync = (): void => {
            saveBtn.disabled = !input.value.trim();
            suggest();
        };
        input.addEventListener('input', sync);
        input.addEventListener('blur', () => (list.hidden = true));
        input.addEventListener('keydown', (e) => {
            e.stopPropagation();
            if (e.key === 'Enter') submit();
        });
        const dialog: Dialog = new Dialog({
            host,
            title: this.t(TEXT.saveTemplateTitle),
            modal: true,
            initialFocusEl: () => input,
            content: body,
            footer: (foot) => {
                foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
                foot.append(button(this.t(TEXT.cancel), false, () => dialog.hide()), saveBtn);
            },
            align: 'center',
            onOpenChange: (open) => {
                if (!open) queueMicrotask(() => dialog.destroy());
            },
        });
        // The saved names drop down past the dialog's edge, over its footer.
        dialog.panel.style.overflow = 'visible';
        dialog.body.style.overflow = 'visible';
        sync();
        dialog.show();
        // The menu that opened this hands focus back to its button as it closes, after the dialog's own focus.
        requestAnimationFrame(() => input.focus());
    }

    /** "Replace it?": Yes runs `onYes`; No, Escape or the close button run `onNo`. */
    private confirmReplace(host: HTMLElement, name: string, onYes: () => void, onNo: () => void): void {
        let yes = false;
        const text = host.ownerDocument.createElement('p');
        text.className = 'vela-dsp-tname-msg';
        text.style.margin = '0';
        text.textContent = this.t(TEXT.replaceTemplate, { name });
        const dialog: Dialog = new Dialog({
            host,
            title: this.t(TEXT.confirmation),
            modal: true,
            align: 'center',
            content: text,
            footer: (foot) => {
                foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
                foot.append(
                    button(this.t(TEXT.no), false, () => dialog.hide()),
                    button(this.t(TEXT.yes), true, () => {
                        yes = true;
                        dialog.hide();
                        onYes();
                    }),
                );
            },
            onOpenChange: (open) => {
                if (open) return;
                if (!yes) onNo();
                queueMicrotask(() => dialog.destroy());
            },
        });
        dialog.show();
    }

    // ── controls ──

    /** The rows of a section that has a tab of its own (text, coordinates, visibility). */
    private fold(body: () => HTMLElement[]): HTMLElement {
        return block(null, ...body());
    }

    /**
     * One line's look on one button: its color, width and dash drawn as they are. A click opens
     * them together, so a row holds one button however many of the three the line has.
     */
    private lineButton(b: Build, title: string, parts: LineParts): HTMLElement {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'vela-dsp-lb';
        btn.title = title;
        btn.setAttribute('aria-label', title);
        btn.setAttribute('aria-haspopup', 'dialog');
        btn.setAttribute('aria-expanded', 'false');
        const sw = document.createElement('span');
        sw.className = 'vela-dsp-lb-sw';
        const preview = document.createElement('span');
        preview.style.display = 'flex';
        if (parts.color) btn.appendChild(sw);
        btn.appendChild(preview);
        const color = (): string => (parts.color ? (readPath(b.live(), parts.color) as string | undefined) || parts.fallback?.() || DEFAULT_DRAWING_COLOR : this.theme.textColor);
        const width = (): number => (parts.width ? Number(readPath(b.live(), parts.width.path) ?? 1) : 1);
        const dash = (): string => (parts.style ? String(readPath(b.live(), parts.style) ?? 'solid') : 'solid');
        b.watch(() => {
            sw.style.background = color();
            preview.innerHTML = linePreview(color(), Math.min(width(), 6), dash());
        });
        btn.addEventListener('pointerdown', (e) => e.stopPropagation());
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (this.linePop?.trigger === btn) {
                this.linePop.hide();
                return;
            }
            this.openLinePop(btn, b, title, parts, color);
        });
        return btn;
    }

    /** An option color left unset follows the theme's ink. */
    private readonly ink = (): string => contrastColor(this.theme.background);

    private openLinePop(anchor: HTMLElement, b: Build, title: string, parts: LineParts, color: () => string): void {
        const t = this.theme;
        const el = this.openPop(anchor, title).el;
        el.classList.add('vela-dsp-lpop');
        const colorPath = parts.color;
        if (colorPath) el.appendChild(buildColorPicker(color(), t, (v) => b.edit({ [colorPath]: v }), { i18n: this.env.i18n?.() ?? null }));
        const wf = parts.width;
        if (wf) {
            const read = (): number => Number(readPath(b.live(), wf.path) ?? 1);
            if ((wf.min ?? 1) > 1) {
                // A marker's broad stroke (the highlighter's 4–60) outgrows the 1–4 ladder.
                const ni = buildFieldControl({ kind: 'number', value: read(), min: wf.min, max: wf.max, step: wf.step ?? 1, integer: true, fill: true, commit: 'blur', title: this.t(TEXT.lineWidth), onChange: (v) => b.edit({ [wf.path]: v }) });
                el.appendChild(ni.el);
            } else {
                el.appendChild(segment(this.t(TEXT.lineWidth), [1, 2, 3, 4].map((w) => ({ value: w, html: widthIcon(w), title: `${w}px` })), read, (v) => b.edit({ [wf.path]: v }), true).el);
            }
        }
        const stylePath = parts.style;
        if (stylePath) {
            el.appendChild(segment(this.t(TEXT.lineStyle), LINE_STYLE_OPTIONS.map((o) => ({ value: o.value, html: dashIcon(o.value), title: this.t(o.label) })), () => String(readPath(b.live(), stylePath) ?? 'solid'), (v) => b.edit({ [stylePath]: v }), true).el);
        }
    }

    /** A small dialog under a panel control, closed by a click elsewhere; one at a time. */
    private openPop(anchor: HTMLElement, label: string): Popover {
        closeOpenPopovers();
        const t = this.theme;
        const pop = new Popover({
            trigger: anchor,
            host: this.mount,
            theme: t,
            position: 'absolute',
            collisionBoundary: this.mount,
            boundaryInset: 4,
            viewportInset: 0,
            sideOffset: 6,
            align: 'start',
            zIndex: 6000,
            onClose: () => {
                anchor.setAttribute('aria-expanded', 'false');
                if (this.linePop === pop) this.linePop = null;
            },
        });
        const el = pop.el;
        el.setAttribute('role', 'dialog');
        el.setAttribute('aria-label', label);
        el.style.cssText += `background:${t.background};border:1px solid var(--vela-border);border-radius:var(--vela-radius-lg);box-shadow:var(--vela-shadow);color:${t.textColor};font:13px ${t.fontFamily};pointer-events:auto;`;
        applyChromeTokens(el, t);
        anchor.setAttribute('aria-expanded', 'true');
        this.linePop = pop;
        pop.show();
        return pop;
    }

    /** A position's stats as one dropdown: it names the ones shown, and opens a checkbox each. */
    private statsButton(b: Build): HTMLElement {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'vela-dsp-multi';
        btn.setAttribute('aria-haspopup', 'dialog');
        btn.setAttribute('aria-expanded', 'false');
        btn.setAttribute('aria-label', this.t(TEXT.stats));
        const text = document.createElement('span');
        const chev = document.createElement('span');
        chev.style.display = 'flex';
        chev.innerHTML = CHEVRON_DOWN;
        btn.append(text, chev);
        const shown = (): Array<(typeof POSITION_STATS)[number]> => {
            const d = b.live();
            return d instanceof PositionTool ? POSITION_STATS.filter((k) => d.stats[k]) : [];
        };
        b.watch(() => {
            const on = shown();
            text.textContent = on.length === POSITION_STATS.length ? this.t(TEXT.all) : on.length === 0 ? this.t(TEXT.none) : on.map((k) => this.t(POSITION_STAT_LABELS[k])).join(', ');
            btn.title = text.textContent;
        });
        btn.addEventListener('pointerdown', (e) => e.stopPropagation());
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            if (this.linePop?.trigger === btn) {
                this.linePop.hide();
                return;
            }
            const el = this.openPop(btn, this.t(TEXT.stats)).el;
            el.classList.add('vela-dsp-lpop', 'vela-dsp-checks');
            for (const k of POSITION_STATS) el.appendChild(this.toggleRow(b, { path: `stats.${k}`, label: POSITION_STAT_LABELS[k], kind: 'boolean' }));
        });
        return btn;
    }

    /** A setting that turns something on: its checkbox and name lead the row, and what it
     *  turns on (a line's look) trails it. */
    private toggleRow(b: Build, f: SettingsField, ...trailing: HTMLElement[]): HTMLElement {
        const read = (): boolean => {
            const v = readPath(b.live(), f.path);
            return v !== false && v != null;
        };
        const set = (v: boolean): void => b.edit({ [f.path]: v });
        const cb = buildFieldControl({ kind: 'switch', checked: read(), onChange: set });
        b.watch(() => cb.setValue?.(read()));
        const r = row(this.t(f.label), ...trailing);
        r.dataset.toggle = '';
        r.prepend(cb.el);
        r.querySelector('.vela-dsp-lab')!.addEventListener('click', () => set(!read()));
        return r;
    }

    /** One end of a line: plain, or an arrowhead. */
    private endToggle(b: Build, title: string, path: string, start: boolean): HTMLElement {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'vela-dsp-end';
        btn.title = title;
        btn.setAttribute('aria-label', title);
        btn.innerHTML = start ? ARROW_START : ARROW_END;
        const read = (): boolean => !!readPath(b.live(), path);
        btn.addEventListener('click', () => b.edit({ [path]: !read() }));
        b.watch(() => btn.setAttribute('aria-pressed', String(read())));
        return btn;
    }

    private seg<T extends string | number>(
        b: Build,
        label: string,
        options: ReadonlyArray<{ value: T; html: string; title?: string }>,
        read: () => T | undefined,
        pick: (v: T) => void,
        full = false,
    ): HTMLElement {
        const s = segment(label, options, read, pick, full);
        b.watch(s.sync);
        return s.el;
    }

    private chip(b: Build, text: string, read: () => boolean, set: (on: boolean) => void, title?: string): HTMLElement {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'vela-dsp-chip';
        btn.textContent = text;
        if (title) {
            btn.title = title;
            btn.setAttribute('aria-label', title);
        }
        if (text === 'B') btn.style.fontWeight = '700';
        if (text === 'I') btn.style.fontStyle = 'italic';
        btn.addEventListener('click', () => set(!read()));
        b.watch(() => btn.setAttribute('aria-pressed', String(read())));
        return btn;
    }

    private swatch(b: Build, title: string, read: () => string, path: string): HTMLElement {
        const ctrl = buildFieldControl({ kind: 'color', theme: this.theme, title, get: read, onChange: (v) => b.edit({ [path]: v }) });
        return ctrl.el;
    }

    private switch(b: Build, read: () => boolean, set: (v: boolean) => void): HTMLElement {
        const sw = buildFieldControl({ kind: 'switch', checked: read(), onChange: set });
        b.watch(() => sw.setValue?.(read()));
        const wrap = document.createElement('div');
        wrap.style.cssText = 'display:flex;flex:1;justify-content:flex-end;';
        wrap.appendChild(sw.el);
        return wrap;
    }

    private number(b: Build, title: string, read: () => number, path: string, f: { min?: number; max?: number; step?: number }): HTMLElement {
        const step = f.step ?? 1;
        const ni = buildFieldControl({
            kind: 'number',
            value: read(),
            min: f.min,
            max: f.max,
            step,
            integer: step >= 1 && Number.isInteger(step),
            fill: false,
            commit: 'blur',
            title,
            onChange: (v) => b.edit({ [path]: v }),
        });
        const input = ni.el.querySelector('input');
        b.watch(() => {
            if (document.activeElement !== input) ni.setValue?.(read());
        });
        return ni.el;
    }
}

// ── helpers ──

/** A tool that computes from numbers the user types: its numbers get a tab of their own. */
function hasInputs(d: Drawing): boolean {
    return d instanceof PositionTool || d instanceof FixedRangeVolumeProfile;
}

/** A row of mutually exclusive buttons; `sync` marks the one `read` names. */
function segment<T extends string | number>(
    label: string,
    options: ReadonlyArray<{ value: T; html: string; title?: string }>,
    read: () => T | undefined,
    pick: (v: T) => void,
    full = false,
): { el: HTMLElement; sync(): void } {
    const el = document.createElement('div');
    el.className = 'vela-dsp-seg';
    el.setAttribute('role', 'group');
    el.setAttribute('aria-label', label);
    if (full) el.dataset.full = '';
    const buttons = options.map((o) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.innerHTML = o.html;
        if (o.title) {
            btn.title = o.title;
            btn.setAttribute('aria-label', o.title);
        }
        btn.addEventListener('click', () => {
            pick(o.value);
            sync();
        });
        el.appendChild(btn);
        return btn;
    });
    const sync = (): void => {
        const cur = read();
        options.forEach((o, i) => buttons[i]!.setAttribute('aria-pressed', String(o.value === cur)));
    };
    sync();
    return { el, sync };
}

/** A line drawn in its color, width and dash. */
function linePreview(color: string, width: number, dash: string): string {
    const d = dash === 'dashed' ? `${3 + width} ${2 + width}` : dash === 'dotted' ? `${width} ${width + 1.5}` : '0';
    return `<svg viewBox="0 0 28 14" width="28" height="14"><path d="M2 7h24" fill="none" stroke="${color}" stroke-width="${width}" stroke-dasharray="${d}"/></svg>`;
}

function block(title: string | null, ...rows: HTMLElement[]): HTMLElement {
    const el = document.createElement('div');
    el.className = 'vela-dsp-block';
    if (title) {
        const h = document.createElement('div');
        h.className = 'vela-dsp-h';
        h.textContent = title;
        el.appendChild(h);
    }
    el.append(...rows);
    return el;
}

function row(label: string, ...controls: HTMLElement[]): HTMLElement {
    const el = document.createElement('div');
    el.className = 'vela-dsp-row';
    const lab = document.createElement('span');
    lab.className = 'vela-dsp-lab';
    lab.textContent = label;
    lab.title = label;
    el.append(lab, ...controls);
    return el;
}

/** A row of controls with no name (the text look that leads its tab). */
function bare(...controls: HTMLElement[]): HTMLElement {
    const el = document.createElement('div');
    el.className = 'vela-dsp-row';
    el.append(...controls);
    return el;
}

function chips(...items: HTMLElement[]): HTMLElement {
    const el = document.createElement('div');
    el.className = 'vela-dsp-chips';
    el.append(...items);
    return el;
}

function separator(): HTMLElement {
    const el = document.createElement('div');
    el.className = 'vela-dsp-msep';
    return el;
}

function button(label: string, primary: boolean, onClick: () => void): HTMLButtonElement {
    return createButton({ text: label, variant: primary ? 'default' : 'outline', size: 'sm', onClick }).el;
}

/** A menu row's text, in the row's text slot. */
function menuText(text: string): HTMLElement {
    const span = document.createElement('span');
    span.className = 'vela-dsp-mi-t';
    span.textContent = text;
    return span;
}

function sizeLabel(size: string | undefined): MessageLike {
    return TEXT_SIZE_OPTIONS.find((o) => o.value === (size ?? 'normal'))?.label ?? size ?? TEXT.normal;
}

/** Read a dotted settings path off a drawing (the read side of `applySettings`). */
/** Which axis an anchor moves on (`none`: fixed by the others). */
function pointFree(d: Drawing, i: number): string {
    const slots = d.anchorSchema().slots;
    return slots[i]?.free ?? slots[slots.length - 1]?.free ?? 'both';
}

/** The anchors the Coordinates tab lists: none for a tool whose points aren't typed in. */
function pointIndices(d: Drawing): number[] {
    if (NO_POINTS.has(d.type) || d.anchors.length > MAX_POINTS) return [];
    return d.anchors.map((_, i) => i).filter((i) => pointFree(d, i) !== 'none');
}

function readPath(d: Drawing, path: string): unknown {
    let cur: unknown = d;
    for (const k of path.split('.')) {
        if (cur == null || typeof cur !== 'object') return undefined;
        cur = (cur as Record<string, unknown>)[k];
    }
    return cur;
}

/** The shared name of a color field and its line-style twin ("Midline color" + "Midline
 *  style" → "Midline"), or null when they don't pair up. */
function pairBase(colorLabel: string, styleLabel: string): string | null {
    const c = /^(.*) colou?r$/i.exec(colorLabel);
    const st = /^(.*) style$/i.exec(styleLabel);
    return c && st && c[1] === st[1] ? c[1]! : null;
}

/** The shared name of an upper / lower color pair ("Upper band color" + "Lower band color" →
 *  "Bands", "Upper fill" + "Lower fill" → "Fill"), or null when they don't pair up. */
function upperLowerBase(upper: string, lower: string): string | null {
    const u = /^Upper (.+)$/i.exec(upper);
    const l = /^Lower (.+)$/i.exec(lower);
    if (!u || !l || u[1] !== l[1]) return null;
    const name = u[1]!.replace(/ colou?r$/i, '');
    const word = name.charAt(0).toUpperCase() + name.slice(1);
    return /fill$/i.test(word) ? word : `${word}s`;
}

function modeOf(showOn: readonly string[] | undefined): ShowMode {
    if (!showOn) return 'all';
    const same = (a: readonly string[]): boolean => a.length === showOn.length && a.every((k) => showOn.includes(k));
    if (same(INTRADAY)) return 'intraday';
    if (same(HIGHER)) return 'higher';
    return 'custom';
}

/** Whether a drawing already wears a style: every setting the style names matches. */
function matchesTemplate(d: Drawing, s: DrawingToolDefaults): boolean {
    const same = (a: unknown, b: unknown): boolean => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
    const style = d.style as unknown as Record<string, unknown>;
    for (const [k, v] of Object.entries(s.style ?? {})) if (!same(style[k], v)) return false;
    const text = (d.text ?? {}) as Record<string, unknown>;
    for (const [k, v] of Object.entries(s.text ?? {})) if (!same(text[k], v)) return false;
    const props = d.serialize().props ?? {};
    for (const [k, v] of Object.entries(s.props ?? {})) if (!same(props[k], v)) return false;
    return Object.keys(s.style ?? {}).length + Object.keys(s.text ?? {}).length + Object.keys(s.props ?? {}).length > 0;
}
