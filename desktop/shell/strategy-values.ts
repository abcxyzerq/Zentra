import type { InputSchema, InputValue } from '../../src/plugin';
import { createInput } from '@luxalgo/vela-ui/input';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createSelect } from '@luxalgo/vela-ui/select';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { el } from '../lib/dom';
import { modal } from '../lib/modal';

export type Values = Record<string, InputValue>;

const NUMERIC = new Set(['int', 'float', 'price']);
const TEXT = new Set(['string', 'text_area', 'symbol', 'timeframe', 'session']);

/** One input's control, or null for a kind this form does not edit (its value is kept). */
function control(host: HTMLElement, s: InputSchema, value: InputValue, set: (v: InputValue) => void): HTMLElement | null {
    if (NUMERIC.has(s.type) && typeof value === 'number') {
        return createNumberInput({ value, min: s.min, max: s.max, step: s.step, integer: s.type === 'int', steppers: false, fill: true, onChange: set }).el;
    }
    if (s.type === 'bool') return createSwitch({ defaultChecked: value === true, onCheckedChange: set }).el;
    if (s.type === 'string' && s.options?.length) {
        return createSelect({ options: s.options.map((o) => ({ value: o, label: o })), value: String(value), size: 'sm', fill: true, list: { host }, onValueChange: set }).el;
    }
    if (TEXT.has(s.type)) return createInput({ value: String(value), size: 'sm', fill: true, onChange: set }).el;
    return null;
}

function section(host: HTMLElement, title: string, schema: readonly InputSchema[], values: Values, edited: Values): HTMLElement[] {
    const rows: HTMLElement[] = [];
    let group: string | undefined;
    for (const s of schema) {
        const input = control(host, s, values[s.key] ?? s.defval, (v) => (edited[s.key] = v));
        if (!input) continue;
        if (s.group && s.group !== group) rows.push(el('div', { className: 'zb-sv-group', textContent: s.group }));
        group = s.group;
        // An empty title is a companion on its inline row (a unit, a type): it reads without a label.
        const label = el('span', { textContent: s.title ?? s.key });
        if (s.tooltip) label.title = s.tooltip;
        rows.push(el('label', 'zb-sv-row', label, input));
    }
    return rows.length ? [el('div', { className: 'zb-sv-head', textContent: title }), ...rows] : [];
}

/**
 * Edit a strategy's backtest inputs and properties. Only the fields the user changes are saved,
 * so a value left alone keeps following the script's own default.
 */
export function editStrategyValues(
    host: HTMLElement,
    name: string,
    schema: { inputs: readonly InputSchema[]; props: readonly InputSchema[] },
    saved: { inputs: Values; props: Values },
    onSave: (next: { inputs: Values; props: Values }) => void,
): void {
    const inputs: Values = {};
    const props: Values = {};
    const body = el(
        'div',
        'zb-sv',
        ...section(host, 'Inputs', schema.inputs, saved.inputs, inputs),
        ...section(host, 'Properties', schema.props, saved.props, props),
    );
    modal(host, `${name}: backtest settings`, [body], {
        text: 'Save',
        run: () => onSave({ inputs: { ...saved.inputs, ...inputs }, props: { ...saved.props, ...props } }),
    });
}
