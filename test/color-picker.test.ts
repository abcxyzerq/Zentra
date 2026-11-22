// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import type { VelaTheme } from '../src/core/options';
import { splitColor, combineColor, buildColorPicker } from '@luxalgo/vela-ui/color-picker';

const theme = { textColor: '#fff', fontFamily: 'sans-serif' } as unknown as VelaTheme;
// The slider machine reports a beat after the event.
const settle = () => new Promise((r) => setTimeout(r, 0));

afterEach(() => document.body.replaceChildren());

describe('color picker custom "+" chooser', () => {
    function mount(color = '#089981', commit?: 'live' | 'release') {
        const picked: string[] = [];
        const root = buildColorPicker(color, theme, (v) => picked.push(v), commit ? { commit } : {});
        document.body.append(root);
        // root → [grid, recentRow, hex, opacity label, opacity row, custom chooser]; recentRow → [swatches, "+"].
        const recentRow = root.children[1] as HTMLElement;
        const recentSwatches = recentRow.children[0] as HTMLElement;
        const plus = root.querySelector<HTMLButtonElement>('[aria-label="Custom color"]')!;
        const chooser = root.children[5] as HTMLElement;
        const area = chooser.querySelector<HTMLElement>('[aria-label="Saturation and brightness"]')!;
        const hue = chooser.querySelector<HTMLElement>('[aria-label="Hue"]')!;
        const hex = chooser.querySelector<HTMLInputElement>('[aria-label="Hex color"]')!;
        const addBtn = [...chooser.querySelectorAll('button')].find((b) => b.textContent === 'Add')!;
        for (const el of [area, hue]) el.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 100, right: 200, bottom: 100, x: 0, y: 0, toJSON: () => ({}) });
        return { root, recentSwatches, plus, chooser, area, hue, hex, addBtn, picked };
    }
    const press = (el: HTMLElement, type: string, x: number, y: number): boolean => el.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: y }));

    it('"+" swaps the palette for the chooser, opened on the current color', () => {
        const { root, plus, chooser, hex } = mount('#ff0000');
        expect(chooser.style.display).toBe('none');
        plus.click();
        expect(chooser.style.display).toBe('');
        expect((root.children[0] as HTMLElement).style.display).toBe('none');
        expect(hex.value).toBe('#ff0000');
    });

    it('dragging the area previews saturation and brightness; the hue strip picks the hue', () => {
        const { plus, area, hue, hex, picked } = mount('#ff0000');
        plus.click();
        press(area, 'pointerdown', 0, 0); // no saturation: white
        press(area, 'pointermove', 0, 100); // no brightness: black
        press(area, 'pointerup', 0, 100); // where the drag ended: nothing new to send
        expect(picked).toEqual(['#ffffff', '#000000']);
        press(area, 'pointerdown', 200, 0);
        press(area, 'pointerup', 200, 0);
        press(hue, 'pointerdown', 0, 100 / 3); // a third down the strip: green
        press(hue, 'pointerup', 0, 100 / 3);
        expect(hex.value).toBe('#00ff00');
        expect(picked[picked.length - 1]).toBe('#00ff00');
    });

    it("'release' previews the drag in the chooser and commits once on release", () => {
        const { plus, area, hex, picked } = mount('#ff0000', 'release');
        plus.click();
        press(area, 'pointerdown', 200, 0);
        press(area, 'pointermove', 0, 0);
        expect(hex.value).toBe('#ffffff');
        expect(picked).toEqual([]);
        press(area, 'pointerup', 0, 0);
        expect(picked).toEqual(['#ffffff']);
    });

    it('Add keeps the color first in the recents and returns to the palette', () => {
        const { root, plus, chooser, hex, addBtn, recentSwatches } = mount();
        plus.click();
        hex.value = 'cc2222';
        hex.dispatchEvent(new Event('change'));
        addBtn.click();
        expect(chooser.style.display).toBe('none');
        expect((root.children[0] as HTMLElement).style.display).toBe('grid');
        expect(recentSwatches.children[0]!.getAttribute('aria-label')).toBe('#cc2222');
    });

    it('a press on the chooser stays inside the picker', () => {
        const { plus, area } = mount();
        plus.click();
        let outer = 0;
        document.body.addEventListener('pointerdown', () => outer++);
        press(area, 'pointerdown', 10, 10);
        expect(outer).toBe(0);
    });

    it('names every swatch by its color and marks the current one pressed', () => {
        const { root } = mount();
        const swatches = [...root.children[0]!.children] as HTMLElement[];
        expect(swatches.every((s) => /^#[0-9a-f]{6}$/i.test(s.getAttribute('aria-label') ?? ''))).toBe(true);
        const [a, b] = [swatches[3]!, swatches[17]!];
        a.click();
        expect(swatches.filter((s) => s.getAttribute('aria-pressed') === 'true')).toEqual([a]);
        b.click();
        expect(swatches.filter((s) => s.getAttribute('aria-pressed') === 'true')).toEqual([b]);
    });
});

describe('color picker opacity slider', () => {
    function mount(commit?: 'live' | 'release'): { track: HTMLElement; knob: HTMLElement; pct: HTMLInputElement; emitted: string[] } {
        const emitted: string[] = [];
        const root = buildColorPicker('#089981', theme, (v) => emitted.push(v), commit ? { commit } : {});
        document.body.append(root);
        // opacity row → [track, "%" box].
        const opRow = root.children[4] as HTMLElement;
        const track = opRow.children[0] as HTMLElement;
        track.getBoundingClientRect = () => ({ left: 100, width: 200, top: 0, height: 13, right: 300, bottom: 13, x: 100, y: 0, toJSON: () => ({}) });
        return { track, knob: track.children[0] as HTMLElement, pct: opRow.children[1] as HTMLInputElement, emitted };
    }
    const down = (track: HTMLElement, clientX: number): boolean => track.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerType: 'mouse', clientX, clientY: 6 }));
    // A mouse move with no button held reads as a release.
    const move = (clientX: number): boolean => document.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse', buttons: 1, clientX, clientY: 6 }));
    const up = (type: 'pointerup' | 'pointercancel', clientX: number): boolean => document.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerType: 'mouse', clientX, clientY: 6 }));

    it("defaults to 'live': every move commits, so a cheap consumer previews the drag on the chart", async () => {
        const { track, pct, emitted } = mount();
        down(track, 120); // 10 %
        await settle();
        move(200); // 50 %
        await settle();
        move(260); // 80 %
        await settle();
        expect(pct.value).toBe('80%');
        expect(emitted).toEqual([combineColor('#089981', 0.1), combineColor('#089981', 0.5), combineColor('#089981', 0.8)]);
        // Release adds nothing: the last move already committed.
        up('pointerup', 260);
        await settle();
        expect(emitted).toHaveLength(3);
    });

    it("'release': previews the opacity while dragging and commits ONCE on release", async () => {
        const { track, pct, emitted } = mount('release');
        down(track, 120); // 10 %
        await settle();
        move(160); // 30 %
        await settle();
        move(200); // 50 %
        await settle();
        move(260); // 80 %
        await settle();
        // The readout previews the drag; nothing is committed yet.
        expect(pct.value).toBe('80%');
        expect(emitted).toEqual([]);
        up('pointerup', 260);
        await settle();
        expect(emitted).toEqual([combineColor('#089981', 0.8)]);
        // A stray move after release changes nothing.
        move(300);
        await settle();
        expect(pct.value).toBe('80%');
        expect(emitted).toHaveLength(1);
    });

    it('a plain click on the track commits once at the clicked opacity, under either policy', async () => {
        for (const commit of ['live', 'release'] as const) {
            const { track, emitted } = mount(commit);
            down(track, 150); // 25 %
            await settle();
            up('pointerup', 150);
            await settle();
            expect(emitted).toEqual([combineColor('#089981', 0.25)]);
        }
    });

    it('the knob is a labelled slider the keyboard steps, one commit per key under either policy', async () => {
        for (const commit of ['live', 'release'] as const) {
            const { knob, emitted } = mount(commit);
            expect(knob.getAttribute('role')).toBe('slider');
            expect(knob.getAttribute('aria-label')).toBe('Opacity');
            expect(knob.getAttribute('aria-valuetext')).toBe('100%');
            knob.focus();
            await settle();
            knob.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
            await settle();
            expect(emitted).toEqual([combineColor('#089981', 0.99)]);
            expect(knob.getAttribute('aria-valuetext')).toBe('99%');
        }
    });

    it('the percentage readout is a text input that sets the opacity when a value is typed', async () => {
        for (const commit of ['live', 'release'] as const) {
            const { knob, pct, emitted } = mount(commit);
            expect(pct.tagName).toBe('INPUT');
            expect(pct.value).toBe('100%');
            pct.value = '35';
            pct.dispatchEvent(new Event('change'));
            expect(emitted).toEqual([combineColor('#089981', 0.35)]);
            expect(pct.value).toBe('35%');
            await settle();
            // The slider follows the typed value without committing it again.
            expect(knob.getAttribute('aria-valuetext')).toBe('35%');
            expect(emitted).toHaveLength(1);
            // "%" suffix accepted; out-of-range values clamp.
            pct.value = '250%';
            pct.dispatchEvent(new Event('change'));
            expect(emitted).toHaveLength(2);
            expect(emitted[1]).toBe('#089981');
            expect(pct.value).toBe('100%');
        }
    });

    it('typed garbage or an unchanged value restores the readout without committing', () => {
        const { pct, emitted } = mount();
        pct.value = 'abc';
        pct.dispatchEvent(new Event('change'));
        expect(pct.value).toBe('100%');
        pct.value = '100';
        pct.dispatchEvent(new Event('change'));
        expect(emitted).toEqual([]);
    });

    it('Enter commits the typed value and keeps the keystroke away from outer shortcuts', () => {
        const { pct, emitted } = mount();
        let outer = 0;
        document.body.addEventListener('keydown', () => outer++);
        pct.focus();
        pct.value = '20';
        pct.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        expect(emitted).toEqual([combineColor('#089981', 0.2)]);
        expect(outer).toBe(0);
        expect(document.activeElement).not.toBe(pct);
    });

    it("'release': a cancelled drag still commits where the pointer was", async () => {
        const { track, emitted } = mount('release');
        down(track, 120);
        await settle();
        move(200); // 50 %
        await settle();
        up('pointercancel', 200);
        await settle();
        expect(emitted).toEqual([combineColor('#089981', 0.5)]);
    });
});

describe('hex input', () => {
    it('commits valid hex including alpha and restores invalid values', () => {
        const emitted: string[] = [];
        const root = buildColorPicker('#089981', theme, (v) => emitted.push(v));
        document.body.append(root);
        const input = root.querySelector<HTMLInputElement>('[aria-label="Hex color"]')!;
        input.value = '#12345680';
        input.dispatchEvent(new Event('change'));
        expect(emitted[emitted.length - 1]).toBe('#12345680');
        input.value = 'wrong';
        input.dispatchEvent(new Event('change'));
        expect(input.value).toBe('#12345680');
        expect(emitted).toHaveLength(1);
    });
});

describe('color picker color math', () => {
    it('splitColor parses #RRGGBB, #RRGGBBAA, #RGB and rgba()', () => {
        expect(splitColor('#38c0fd')).toEqual({ hex6: '#38c0fd', alpha: 1 });
        const a = splitColor('#38c0fd80');
        expect(a.hex6).toBe('#38c0fd');
        expect(a.alpha).toBeCloseTo(128 / 255, 3);
        expect(splitColor('#0af')).toEqual({ hex6: '#00aaff', alpha: 1 });
        const r = splitColor('rgba(56, 192, 253, 0.5)');
        expect(r.hex6).toBe('#38c0fd');
        expect(r.alpha).toBeCloseTo(0.5, 3);
    });

    it('combineColor → #RRGGBB when opaque, #RRGGBBAA otherwise', () => {
        expect(combineColor('#38c0fd', 1)).toBe('#38c0fd');
        expect(combineColor('#38c0fd', 0.5)).toBe('#38c0fd80'); // 0.5·255 = 128 = 0x80
        expect(combineColor('#38c0fd', 0.35)).toBe('#38c0fd59'); // 0.35·255 ≈ 89 = 0x59
        expect(combineColor('#38c0fd', 0)).toBe('#38c0fd00');
    });
});
