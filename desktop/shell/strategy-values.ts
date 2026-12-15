import type { InputSchema, InputValue } from '../../src/plugin';
import { createInput } from '@luxalgo/vela-ui/input';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createSelect } from '@luxalgo/vela-ui/select';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { el } from '../lib/dom';

export type Values = Record<string, InputValue>;

const NUMERIC = new Set(['int', 'float', 'price']);
const TEXT = new Set(['string', 'text_area', 'symbol', 'timeframe', 'session']);

/** One input's control, or null for a kind this form does not edit (its value is kept). */
function control(host: HTMLElement, s: InputSchema, value: InputValue, set: (v: InputValue) => void): HTMLElement | null {
    if (NUMERIC.has(s.type) && typeof value === 'number') {
        return createNumberInput({ value, min: s.min, max: s.max, step: s.step, integer: s.type === 'int', steppers: false, fill: true, onChange: set }).el;
    }
    if (s.type === 'bool') return createSwitch({ defaultChecked: value === true, label: s.title || s.key, onCheckedChange: set }).el;
    if (s.type === 'string' && s.options?.length) {
        return createSelect({ options: s.options.map((o) => ({ value: o, label: o })), value: String(value), size: 'sm', fill: true, list: { host }, onValueChange: set }).el;
    }
    if (TEXT.has(s.type)) return createInput({ value: String(value), size: 'sm', fill: true, onChange: set }).el;
    return null;
}

/**
 * Rows of label and control for `schema`, one per input this form edits, under their group
 * headings. A changed control reports at once through `onChange`.
 */
export function valueFields(host: HTMLElement, schema: readonly InputSchema[], values: Values, onChange: (key: string, value: InputValue) => void): HTMLElement[] {
    const rows: HTMLElement[] = [];
    let group: string | undefined;
    for (const s of schema) {
        const input = control(host, s, values[s.key] ?? s.defval, (v) => onChange(s.key, v));
        if (!input) continue;
        if (s.group && s.group !== group) rows.push(el('div', { className: 'zb-sv-group', textContent: s.group }));
        group = s.group;
        // An empty title is a companion on its inline row (a unit, a type): it reads without a label.
        const label = el('span', { textContent: s.title ?? s.key });
        if (s.tooltip) label.title = s.tooltip;
        // A switch is a <label> of its own: a second one around it would toggle it twice a click.
        rows.push(el(s.type === 'bool' ? 'div' : 'label', 'zb-sv-row', label, input));
    }
    return rows;
}

/** How many of `values` differ from their input's default in `schema`. */
export function changedCount(schema: readonly InputSchema[], values: Values): number {
    return schema.filter((s) => s.key in values && values[s.key] !== s.defval).length;
}
