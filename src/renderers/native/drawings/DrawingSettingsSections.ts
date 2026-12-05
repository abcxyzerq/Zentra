import type { VelaTheme } from '../../../core/options';
import { msg } from '../../../core/i18n/message';
import type { MessageLike } from '../../../core/i18n/types';
import type { FrvpStyle } from '../../../core/drawings';
import { FixedRangeVolumeProfile, LINE_STYLE_OPTIONS, POSITION_STATS, POSITION_STAT_LABELS, PositionTool, QTY_PRECISION_OPTIONS, RISK_UNIT_OPTIONS } from '../../../core/drawings';
import { contrastColor } from '../../shared/drawing-geometry';
import { fieldRow, fieldSection, buildFieldControl } from '@luxalgo/vela-ui/field';
import type { SelectOption } from '@luxalgo/vela-ui/select';
import type { SettingsActions } from './DrawingSettingsPopup';

const TEXT = {
    levels: msg('drawing.section.levels', 'Levels'),
    entryPrice: msg('drawing.section.entryPrice', 'Entry price'),
    takeProfit: msg('drawing.section.takeProfit', 'Take profit'),
    stopLoss: msg('drawing.section.stopLoss', 'Stop loss'),
    takeProfitTicks: msg('drawing.section.takeProfitTicks', 'Take profit ticks'),
    stopLossTicks: msg('drawing.section.stopLossTicks', 'Stop loss ticks'),
    sizing: msg('drawing.section.sizing', 'Sizing'),
    accountSize: msg('drawing.position.accountSize', 'Account size'),
    lotSize: msg('drawing.position.lotSize', 'Lot size'),
    risk: msg('drawing.position.risk', 'Risk'),
    qtyPrecision: msg('drawing.position.qtyPrecision', 'Qty precision'),
    stats: msg('drawing.section.stats', 'Stats'),
    compact: msg('drawing.position.compact', 'Compact stats mode'),
    alwaysShowStats: msg('drawing.position.alwaysShowStats', 'Always show stats'),
    priceLabels: msg('drawing.position.priceLabels', 'Price labels'),
    rowSize: msg('drawing.anchoredvolumeprofile.rowSize', 'Row Size'),
    valueAreaVolume: msg('drawing.anchoredvolumeprofile.valueAreaVolume', 'Value Area Volume'),
    placement: msg('drawing.anchoredvolumeprofile.placement', 'Placement'),
    volume: msg('drawing.anchoredvolumeprofile.volume', 'Volume'),
    volumeProfile: msg('drawing.anchoredvolumeprofile.volumeProfile', 'Volume profile'),
    values: msg('drawing.anchoredvolumeprofile.values', 'Values'),
    upVolume: msg('drawing.section.upVolume', 'Up Volume'),
    downVolume: msg('drawing.section.downVolume', 'Down Volume'),
    valueAreaUp: msg('drawing.section.valueAreaUp', 'Value Area Up'),
    valueAreaDown: msg('drawing.section.valueAreaDown', 'Value Area Down'),
    vah: msg('drawing.section.vah', 'VAH'),
    val: msg('drawing.section.val', 'VAL'),
    poc: msg('drawing.section.poc', 'POC'),
    developingPOC: msg('drawing.section.developingPOC', 'Developing POC'),
    developingVA: msg('drawing.section.developingVA', 'Developing VA'),
};


/**
 * The rich, per-type sections of the drawing settings panel — the parts a schema field list
 * can't express (a position's sizing maths, a profile's level lines).
 * Each appends its rows to a field grid and edits through the panel's actions.
 */

/** Resolves display text in the chart's language. */
export type SectionText = (m: MessageLike, values?: Record<string, string | number>) => string;

const FRVP_ANCHOR: ReadonlyArray<{ value: string; label: MessageLike }> = [
    { value: 'right', label: msg('drawing.fixedrangevp.anchor.right', 'Right') },
    { value: 'left', label: msg('drawing.fixedrangevp.anchor.left', 'Left') },
];
const AVP_VOLUME: ReadonlyArray<{ value: string; label: MessageLike }> = [
    { value: 'updown', label: msg('drawing.fixedrangevp.volumeMode.updown', 'Up/Down') },
    { value: 'total', label: msg('drawing.fixedrangevp.volumeMode.total', 'Total') },
    { value: 'delta', label: msg('drawing.fixedrangevp.volumeMode.delta', 'Delta') },
];

/** Options with their labels in the chart's language. */
function choices(options: ReadonlyArray<{ value: string; label: MessageLike }>, t: SectionText): SelectOption[] {
    return options.map((o) => ({ value: o.value, label: t(o.label) }));
}

/** Long / Short position: its three price levels (and their distances in ticks), the sizing
 *  that turns the risk into a quantity, and which stats show. */
export function buildPositionSection(grid: HTMLElement, drawing: PositionTool, actions: SettingsActions, theme: VelaTheme, t: SectionText): void {
    const live = (): PositionTool => {
        const d = actions.resolve();
        return d instanceof PositionTool ? d : drawing;
    };
    const refreshers: Array<() => void> = [];
    const refreshAll = (): void => refreshers.forEach((f) => f());
    const fmt = (n: number): number => Math.round(n * 1e8) / 1e8;

    type NumberPath = 'entryPrice' | 'targetPrice' | 'stopPrice' | 'targetTicks' | 'stopTicks' | 'accountSize' | 'lotSize' | 'risk';
    const numberControl = (path: NumberPath, integer = false): HTMLElement => {
        const ctrl = buildFieldControl({
            kind: 'number',
            value: fmt(live()[path]),
            ...(integer ? { integer: true, min: 1, step: 1 } : { min: 0 }),
            fill: false,
            commit: 'blur',
            onChange: (n) => {
                actions.patch({ [path]: n });
                refreshAll(); // the other levels may have moved with it (clamped), and the ticks with the prices
            },
        });
        refreshers.push(() => {
            if (document.activeElement !== ctrl.el.querySelector('input')) ctrl.setValue?.(fmt(live()[path]));
        });
        return ctrl.el;
    };
    const selectControl = (path: 'riskUnit' | 'qtyPrecision', options: ReadonlyArray<{ value: string; label: MessageLike }>): HTMLElement => {
        const ctrl = buildFieldControl({ kind: 'select', options: choices(options, t), value: live()[path], fill: false, theme, onChange: (v) => actions.patch({ [path]: v }) });
        refreshers.push(() => ctrl.setValue?.(live()[path]));
        return ctrl.el;
    };
    const toggleRow = (label: string, path: string, get: () => boolean): void => {
        grid.appendChild(fieldRow({ label, bool: true, toggle: { checked: get(), onChange: (v) => actions.patch({ [path]: v }), get } }));
    };

    grid.appendChild(fieldSection(t(TEXT.levels), { variant: 'inputs', first: true }));
    grid.appendChild(fieldRow({ label: t(TEXT.entryPrice), control: numberControl('entryPrice') }));
    grid.appendChild(fieldRow({ label: t(TEXT.takeProfit), control: numberControl('targetPrice') }));
    if (live().tick > 0) grid.appendChild(fieldRow({ label: t(TEXT.takeProfitTicks), control: numberControl('targetTicks', true) }));
    grid.appendChild(fieldRow({ label: t(TEXT.stopLoss), control: numberControl('stopPrice') }));
    if (live().tick > 0) grid.appendChild(fieldRow({ label: t(TEXT.stopLossTicks), control: numberControl('stopTicks', true) }));

    grid.appendChild(fieldSection(t(TEXT.sizing), { variant: 'inputs' }));
    grid.appendChild(fieldRow({ label: t(TEXT.accountSize), control: numberControl('accountSize') }));
    grid.appendChild(fieldRow({ label: t(TEXT.lotSize), control: numberControl('lotSize') }));
    const risk = document.createElement('div');
    risk.style.display = 'flex';
    risk.style.gap = '6px';
    risk.append(numberControl('risk'), selectControl('riskUnit', RISK_UNIT_OPTIONS));
    grid.appendChild(fieldRow({ label: t(TEXT.risk), control: risk }));
    grid.appendChild(fieldRow({ label: t(TEXT.qtyPrecision), control: selectControl('qtyPrecision', QTY_PRECISION_OPTIONS) }));

    grid.appendChild(fieldSection(t(TEXT.stats), { variant: 'inputs' }));
    for (const k of POSITION_STATS) toggleRow(t(POSITION_STAT_LABELS[k]), `stats.${k}`, () => live().stats[k]);
    toggleRow(t(TEXT.compact), 'compact', () => live().compact);
    toggleRow(t(TEXT.alwaysShowStats), 'alwaysShowStats', () => live().alwaysShowStats);
    toggleRow(t(TEXT.priceLabels), 'priceLabels', () => live().priceLabels);
    refreshAll();
}

/** Fixed-range volume profile: rows, value area, colors and its level lines. */
export function buildProfileSection(grid: HTMLElement, drawing: FixedRangeVolumeProfile, actions: SettingsActions, theme: VelaTheme, t: SectionText): void {
    const styleOf = (): FrvpStyle => {
        const d = actions.resolve();
        return d instanceof FixedRangeVolumeProfile ? d.frvp : drawing.frvp;
    };
    const s = styleOf();

    const numberRow = (label: string, path: keyof FrvpStyle, min: number, max: number, step: number, integer = true): void => {
        grid.appendChild(fieldRow({
            label,
            control: buildFieldControl({
                kind: 'number',
                value: s[path] as number,
                min,
                max,
                step,
                integer,
                fill: false,
                commit: 'blur',
                onChange: (n) => actions.patch({ [`frvp.${path}`]: n }),
            }).el,
        }));
    };
    numberRow(t(TEXT.rowSize), 'rows', 1, 500, 1);
    numberRow(t(TEXT.valueAreaVolume), 'valueAreaPct', 0, 100, 1);
    numberRow(t(msg('drawing.anchoredvolumeprofile.width', 'Width (% of the box)')), 'widthPct', 0, 100, 1);
    for (const [label, path] of [[TEXT.volumeProfile, 'showProfile'], [TEXT.values, 'showValues']] as const) {
        grid.appendChild(fieldRow({
            label: t(label),
            control: buildFieldControl({
                kind: 'switch',
                checked: Boolean(s[path as 'showProfile' | 'showValues']),
                onChange: (v) => actions.patch({ [`frvp.${path}`]: v }),
            }).el,
        }));
    }
    grid.appendChild(fieldRow({
        label: t(TEXT.volume),
        control: buildFieldControl({
            kind: 'select',
            options: choices(AVP_VOLUME, t),
            value: s.volumeMode,
            fill: false,
            theme: theme,
            onChange: (v) => actions.patch({ 'frvp.volumeMode': v }),
        }).el,
    }));
    grid.appendChild(fieldRow({
        label: t(TEXT.placement),
        control: buildFieldControl({
            kind: 'select',
            options: choices(FRVP_ANCHOR, t),
            value: s.anchor,
            fill: false,
            theme: theme,
            onChange: (v) => actions.patch({ 'frvp.anchor': v }),
        }).el,
    }));

    const colorRow = (label: string, path: keyof FrvpStyle): void => {
        grid.appendChild(fieldRow({
            label,
            fit: true,
            control: buildFieldControl({
                kind: 'color',
                theme: theme,
                get: () => styleOf()[path] as string,
                onChange: (v) => actions.patch({ [`frvp.${path}`]: v }),
            }).el,
        }));
    };
    colorRow(t(TEXT.upVolume), 'upColor');
    colorRow(t(TEXT.downVolume), 'downColor');
    colorRow(t(TEXT.valueAreaUp), 'vaUpColor');
    colorRow(t(TEXT.valueAreaDown), 'vaDownColor');

    const styles = choices(LINE_STYLE_OPTIONS, t);
    const levelRow = (label: string, showPath: keyof FrvpStyle, colorPath: keyof FrvpStyle, stylePath: keyof FrvpStyle): void => {
        const row = document.createElement('div');
        row.className = 'vela-field-span';
        row.dataset.slot = 'field-span';
        row.style.cssText = 'display:flex;align-items:center;gap:8px;';
        const sw = buildFieldControl({
            kind: 'switch',
            checked: Boolean(s[showPath]),
            onChange: (v) => actions.patch({ [`frvp.${showPath}`]: v }),
        });
        const lbl = document.createElement('span');
        lbl.className = 'vela-field-label';
        lbl.dataset.slot = 'field-label';
        lbl.style.flex = '1';
        lbl.textContent = label;
        let cur = (s[colorPath] as string | undefined) ?? contrastColor(theme.background);
        const col = buildFieldControl({
            kind: 'color',
            theme: theme,
            get: () => cur,
            onChange: (v) => {
                cur = v;
                actions.patch({ [`frvp.${colorPath}`]: v });
            },
        });
        const style = buildFieldControl({
            kind: 'select',
            options: styles,
            value: s[stylePath] as string,
            fill: false,
            theme: theme,
            onChange: (v) => actions.patch({ [`frvp.${stylePath}`]: v }),
        });
        row.append(sw.el, lbl, col.el, style.el);
        grid.appendChild(row);
    };
    levelRow(t(TEXT.vah), 'showVah', 'vahColor', 'vahStyle');
    levelRow(t(TEXT.val), 'showVal', 'valColor', 'valStyle');
    levelRow(t(TEXT.poc), 'showPoc', 'pocColor', 'pocStyle');
    levelRow(t(TEXT.developingPOC), 'showDevelopingPoc', 'developingPocColor', 'developingPocStyle');
    levelRow(t(TEXT.developingVA), 'showDevelopingVa', 'developingVaColor', 'developingVaStyle');
    grid.appendChild(fieldRow({
        label: t(msg('drawing.fixedrangevp.priceLabels', 'Labels on price scale')),
        control: buildFieldControl({
            kind: 'switch',
            checked: s.priceLabels,
            onChange: (v) => actions.patch({ 'frvp.priceLabels': v }),
        }).el,
    }));
}
