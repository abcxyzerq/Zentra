// The gallery's lists and sections: a replay slider and a journal's month of P&L.
import { createButton } from '@luxalgo/vela-ui/button';
import { createMonthGrid, type MonthGridDay } from '@luxalgo/vela-ui/month-grid';
import { createSlider } from '@luxalgo/vela-ui/slider';

type Row = (label: string, ...children: HTMLElement[]) => void;

const div = (style: string, ...children: (Node | string)[]): HTMLDivElement => {
    const el = document.createElement('div');
    el.style.cssText = style;
    el.append(...children);
    return el;
};
const span = (text: string, style = ''): HTMLSpanElement => {
    const el = document.createElement('span');
    el.textContent = text;
    el.style.cssText = style;
    return el;
};
const muted = 'color: var(--vela-fg-muted); font-size: 11px; font-variant-numeric: tabular-nums;';

export function sliderGallery(row: Row): void {
    const steps = 200;
    const first = Date.UTC(2026, 0, 2);
    const last = Date.UTC(2026, 10, 6);
    const day = (step: number): string => new Date(first + ((last - first) * step) / steps).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric', timeZone: 'UTC' });
    const preview = span('', muted);
    const committed = span('', muted);
    const paint = (v: number, done: boolean): void => {
        preview.textContent = `Dragging ${day(v)}`;
        if (done) committed.textContent = `Seeked to ${day(v)}`;
    };
    const slider = createSlider({ min: 0, max: steps, defaultValue: 120, label: 'Replay position', valueText: day, onValueChange: (v) => paint(v, false), onValueCommit: (v) => paint(v, true) });
    paint(120, true);
    row('replay', div('width:320px;display:flex;flex-direction:column;gap:6px;', slider.el, div('display:flex;justify-content:space-between;', span(day(0), muted), span(day(steps), muted)), div('display:flex;gap:12px;', preview, committed)));

    const opacity = span('35%', muted);
    const fine = createSlider({ min: 0, max: 1, step: 0.01, defaultValue: 0.35, label: 'Opacity', valueText: (v) => `${Math.round(v * 100)}%`, onValueChange: (v) => (opacity.textContent = `${Math.round(v * 100)}%`) });
    row('steps', div('width:240px;display:flex;align-items:center;gap:10px;', fine.el, opacity));
    row('disabled', div('width:240px;', createSlider({ defaultValue: 70, disabled: true, label: 'Disabled' }).el));
    row('vertical', div('height:96px;', createSlider({ defaultValue: 30, orientation: 'vertical', label: 'Volume' }).el));
}

export function monthGallery(row: Row): void {
    const days: Record<string, MonthGridDay> = {};
    const pnl = [412.5, -120.25, 0, 88, 260.4, -45.1, 1240, -310.75, 64.2, 158, -22.4, 305.6, -98.3, 0, 47.9, 512.25, -205];
    let i = 0;
    for (let d = 2; d <= 27; d++) {
        const date = `2026-11-${String(d).padStart(2, '0')}`;
        const weekday = new Date(`${date}T12:00:00Z`).getUTCDay();
        if (weekday === 0 || weekday === 6 || d === 13) continue;
        const v = pnl[i++ % pnl.length]!;
        const trades = 1 + (i % 4);
        days[date] = { value: `${v > 0 ? '+' : ''}${v.toFixed(2)}`, detail: `${trades} trade${trades > 1 ? 's' : ''}`, tone: v > 0 ? 'profit' : v < 0 ? 'loss' : 'neutral' };
    }
    const opened = span('Press a day, or walk them with the arrow keys.', muted);
    const grid = createMonthGrid({ month: '2026-11', days, today: '2026-11-06', onSelect: (date) => (opened.textContent = `Opened ${date}`) });
    const label = span('November 2026', 'font-size:13px;font-weight:600;color:var(--vela-fg-bright);flex:1;');
    const months = ['October 2026', 'November 2026', 'December 2026'];
    let at = 1;
    const step = (d: -1 | 1): void => {
        at = Math.max(0, Math.min(2, at + d));
        grid.setMonth(`2026-${String(10 + at).padStart(2, '0')}`);
        label.textContent = months[at]!;
    };
    const nav = div(
        'display:flex;align-items:center;gap:2px;margin-bottom:8px;',
        label,
        createButton({ icon: 'chevron-left', label: 'Previous month', variant: 'ghost', size: 'icon-xs', onClick: () => step(-1) }).el,
        createButton({ icon: 'chevron-right', label: 'Next month', variant: 'ghost', size: 'icon-xs', onClick: () => step(1) }).el,
    );
    row('journal', div('width:420px;', nav, grid.el, div('margin-top:8px;', opened)));
}
