import { describe, expect, it } from 'vitest';

// The side panel rules in desktop/README.md ("Side panels"), checked on every file that
// registers a panel.
type RawGlob = (pattern: string, options: { query: string; import: string; eager: true }) => Record<string, string>;
const panels = Object.entries((import.meta as unknown as { glob: RawGlob }).glob('../desktop/**/*.ts', { query: '?raw', import: 'default', eager: true }))
    .map(([path, text]) => ({ file: path.replace(/^\.\.\/desktop\//, ''), text }))
    .filter((f) => f.text.includes('registerSidePanel('));
/** A font family named outright, rather than the app's `var(--vela-font)`. */
const FAMILY = /serif|system-ui|monospace|segoe|arial|helvetica|georgia|roboto/i;

describe('Zentra side panels', () => {
    it('finds the panels', () => {
        expect(panels.map((p) => p.file)).toContain('shell/backtest-panel.ts');
    });

    it('sit beside the charts, under the top bar', () => {
        const column = panels.filter((p) => /placement:\s*'column'/.test(p.text)).map((p) => p.file);
        expect(column).toEqual([]);
    });

    it('write in the app face', () => {
        const own = panels.flatMap((p) =>
            [...p.text.matchAll(/font(?:-family)?\s*:\s*([^;}`]+)/g)]
                .map((m) => m[1]!.trim())
                .filter((v) => FAMILY.test(v) && !v.includes('var(--vela-font'))
                .map((v) => `${p.file}: ${v}`),
        );
        expect(own).toEqual([]);
    });
});
