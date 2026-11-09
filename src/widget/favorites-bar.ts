// Favorites bar — a floating strip over the chart holding every starred drawing tool, so
// a favorite is one click away without opening a toolbar flyout. Widget chrome over data
// only: the shell hands it the toolbar definition (icons + names), the favorite set and
// the armed tool, and it reports a press through `onArm`. Hidden while nothing is starred.
import type { DrawingTypeKey, ToolbarDefinition, ToolDefinition } from '../core/drawings';
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import type { Translator } from '../core/i18n/types';
import { injectChromeStyles } from '../ui/chromeStyles';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { css } from '@luxalgo/vela-ui/css';
import { t } from '@luxalgo/vela-ui/t';

const TEXT = {
    label: msg('widget.favoritesBar.label', 'Favorite drawing tools'),
    move: msg('widget.favoritesBar.move', 'Move favorites bar'),
};

const STYLE_ID = 'vela-widget-favorites-bar';
const CSS = css`@layer vela.chrome {

.vela-favbar {
    position: absolute;
    inset-inline-start: 50%;
    top: 8px;
    transform: translateX(-50%);
    z-index: 12;
    display: flex;
    align-items: center;
    gap: 2px;
    max-width: calc(100% - 96px);
    padding: 3px;
    box-sizing: border-box;
    overflow-x: auto;
    border: 1px solid ${t.border.strong};
    border-radius: ${t.radius.lg};
    background: ${t.surface};
    box-shadow: ${t.shadow.dialog};
    color: ${t.fg.muted};
}
.vela-favbar[hidden] { display: none; }
.vela-favbar-btn {
    all: unset;
    flex: none;
    box-sizing: border-box;
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: ${t.radius.md};
    cursor: pointer;
    transition: background ${t.dur.fast} ease, color ${t.dur.fast} ease;
}
.vela-favbar-btn:hover { background: ${t.hover}; color: ${t.fg.bright}; }
.vela-favbar-btn[data-active='1'] { background: ${t.active}; color: ${t.fg.bright}; }
.vela-favbar-btn:focus-visible { outline: 2px solid ${t.accent}; outline-offset: -2px; }
.vela-favbar-btn svg { width: 18px; height: 18px; }
.vela-favbar-grip {
    all: unset;
    flex: none;
    box-sizing: border-box;
    width: 18px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: grab;
    touch-action: none;
    color: ${t.fg.faint};
}
.vela-favbar-grip:hover { color: ${t.fg.muted}; }
.vela-favbar[data-dragging='1'] .vela-favbar-grip { cursor: grabbing; }
.vela-favbar-grip svg { width: 14px; height: 14px; }

}`;

export class FavoritesBar {
    private readonly el: HTMLElement;
    private def: ToolbarDefinition = { groups: [] };
    private favorites: DrawingTypeKey[] = [];
    private active: DrawingTypeKey | null = null;
    private readonly grip: HTMLButtonElement;

    constructor(
        host: HTMLElement,
        private readonly onArm: (type: DrawingTypeKey | null) => void,
        private readonly i18n: (() => Translator) | null = null,
    ) {
        const doc = host.ownerDocument;
        injectChromeStyles(STYLE_ID, CSS, doc);
        this.el = doc.createElement('div');
        this.el.className = 'vela-favbar';
        this.el.setAttribute('role', 'toolbar');
        this.el.hidden = true;
        this.grip = doc.createElement('button');
        this.grip.type = 'button';
        this.grip.className = 'vela-favbar-grip';
        this.grip.setAttribute('aria-label', textOf(this.i18n?.() ?? null, TEXT.move));
        this.grip.appendChild(iconEl('grip', doc));
        this.grip.addEventListener('pointerdown', (e) => this.startDrag(e, host));
        host.appendChild(this.el);
        this.render();
    }

    /** Press the grip and drag: the bar leaves its centered default and follows the pointer, kept inside the host. */
    private startDrag(e: PointerEvent, host: HTMLElement): void {
        if (e.button !== 0) return;
        e.preventDefault();
        const hostRect = host.getBoundingClientRect();
        const rect = this.el.getBoundingClientRect();
        const grabX = e.clientX - rect.left;
        const grabY = e.clientY - rect.top;
        this.el.style.transform = 'none';
        this.el.dataset.dragging = '1';
        const place = (clientX: number, clientY: number): void => {
            const left = Math.min(Math.max(clientX - grabX - hostRect.left, 0), Math.max(0, hostRect.width - rect.width));
            const top = Math.min(Math.max(clientY - grabY - hostRect.top, 0), Math.max(0, hostRect.height - rect.height));
            this.el.style.left = `${left}px`;
            this.el.style.top = `${top}px`;
        };
        place(e.clientX, e.clientY);
        const move = (ev: PointerEvent): void => place(ev.clientX, ev.clientY);
        const up = (): void => {
            delete this.el.dataset.dragging;
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
            window.removeEventListener('pointercancel', up);
        };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
        window.addEventListener('pointercancel', up);
    }

    setDefinition(def: ToolbarDefinition): void {
        this.def = def;
        this.render();
    }

    /** The starred tools, in the order they were starred. */
    setFavorites(types: readonly DrawingTypeKey[]): void {
        this.favorites = [...types];
        this.render();
    }

    setActiveTool(type: DrawingTypeKey | null): void {
        this.active = type;
        for (const b of this.el.querySelectorAll<HTMLElement>('.vela-favbar-btn')) {
            b.dataset.active = b.dataset.tool === type ? '1' : '';
        }
    }

    destroy(): void {
        this.el.remove();
    }

    private tool(type: DrawingTypeKey): ToolDefinition | null {
        for (const g of this.def.groups) {
            const hit = g.tools.find((x) => x.type === type);
            if (hit) return hit;
        }
        return null;
    }

    private render(): void {
        const doc = this.el.ownerDocument;
        this.el.setAttribute('aria-label', textOf(this.i18n?.() ?? null, TEXT.label));
        this.grip.setAttribute('aria-label', textOf(this.i18n?.() ?? null, TEXT.move));
        this.el.replaceChildren(this.grip);
        for (const type of this.favorites) {
            const tool = this.tool(type);
            if (!tool) continue; // starred tool absent from this toolbar (a custom group set)
            const b = doc.createElement('button');
            b.type = 'button';
            b.className = 'vela-favbar-btn';
            b.dataset.tool = type;
            b.dataset.active = type === this.active ? '1' : '';
            b.title = tool.label;
            b.setAttribute('aria-label', tool.label);
            b.innerHTML = tool.icon;
            b.addEventListener('click', () => this.onArm(this.active === type ? null : type));
            this.el.appendChild(b);
        }
        this.el.hidden = this.el.childElementCount <= 1; // the grip alone is not a bar
    }
}
