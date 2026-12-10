// @vitest-environment jsdom
// The quick wheel listens on the window, and those listeners hold its workspace: a closed tab's
// workspace (every chart and canvas in it) stayed in memory until the wheel's teardown ran with it.
import { describe, it, expect, vi } from 'vitest';
import { installQuickWheel } from '../desktop/shell/quick-wheel';
import { widgetAttachments } from '../src/widget/contributions';
import type { VelaWorkspace } from '../src/workspace';

describe('quick wheel teardown', () => {
    it('the workspace attachment teardown removes the wheel’s window listeners', () => {
        const root = document.createElement('div');
        document.body.appendChild(root);
        installQuickWheel({ root } as unknown as VelaWorkspace);
        const remove = vi.spyOn(window, 'removeEventListener');
        const att = widgetAttachments().find((a) => a.id === 'desktop.quick-wheel')!;
        att.mount({ host: root } as never)();
        expect(remove.mock.calls.map((c) => c[0]).sort()).toEqual(['blur', 'keydown', 'keyup', 'pointerdown', 'pointermove']);
        remove.mockRestore();
    });
});
