import type { VelaTheme } from '../../../core/options';
import { msg } from '../../../core/i18n/message';
import type { MessageLike } from '../../../core/i18n/types';
import { PositionTool, QTY_PRECISION_OPTIONS, RISK_UNIT_OPTIONS } from '../../../core/drawings';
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
};


/**
 * The rich, per-type sections of the drawing settings panel — the parts a schema field list
 * can't express (a position's sizing maths).
 * Each appends its rows to a field grid and edits through the panel's actions.
 */

/** Resolves display text in the chart's language. */
export type SectionText = (m: MessageLike, values?: Record<string, string | number>) => string;

/** Options with their labels in the chart's language. */
function choices(options: ReadonlyArray<{ value: string; label: MessageLike }>, t: SectionText): SelectOption[] {
    return options.map((o) => ({ value: o.value, label: t(o.label) }));
}

/** Long / Short position: its three price levels (and their distances in ticks) and the
 *  sizing that turns the risk into a quantity. */
export function buildPositionInputs(grid: HTMLElement, drawing: PositionTool, actions: SettingsActions, theme: VelaTheme, t: SectionText): void {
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

    refreshAll();
}
