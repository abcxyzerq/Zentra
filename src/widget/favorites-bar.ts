// Favorites bar — a floating strip over the chart holding every starred drawing tool, so
// a favorite is one click away without opening a toolbar flyout. Widget chrome over data
// only: the shell hands it the toolbar definition (icons + names), the favorite set and
// the armed tool, and it reports a press through `onArm` and a drag-reorder through
// `onReorder`. Hidden while nothing is starred.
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
    reorder: msg('widget.favoritesBar.reorder', '{tool} (drag or Alt+Arrow keys to reorder)'),
};

/** Pointer travel before a press on a tool turns into a reorder drag. */
const DRAG_SLOP_PX = 4;
/** A click this soon after a reorder drag ended belongs to the drag, not to the tool. */
const CLICK_AFTER_DRAG_MS = 250;

/** Where the user last dragged the bar (host pixels), shared by every chart and kept across restarts. */
const POSITION_KEY = 'vela.favoritesBar.shellPosition';
/** The same, saved while the bar lived inside the chart grid: anchor pixels. */
const ANCHOR_POSITION_KEY = 'vela.favoritesBar.position';

function readPosition(key: string): { left: number; top: number } | null {
    try {
        const p = JSON.parse(localStorage.getItem(key) ?? 'null') as { left?: unknown; top?: unknown } | null;
        return p && typeof p.left === 'number' && typeof p.top === 'number' ? { left: p.left, top: p.top } : null;
    } catch {
        return null;
    }
}

const STYLE_ID = 'vela-widget-favorites-bar';
const CSS = css`@layer vela.chrome {

.vela-favbar {
    position: absolute;
    display: flex;
    align-items: center;
    gap: 2px;
    width: max-content;
    max-width: calc(100% - 96px);
    padding: 3px;
    box-sizing: border-box;
    overflow-x: auto;
    border: 1px solid ${t.border.strong};
    border-radius: ${t.radius.lg};
    background: ${t.surface};
    box-shadow: ${t.shadow.dialog};
    color: ${t.fg};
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
.vela-favbar-btn[data-active='1'] { background: color-mix(in srgb, ${t.accent} 16%, transparent); color: ${t.accent}; }
.vela-favbar-btn:focus-visible { outline: 2px solid ${t.accent}; outline-offset: -2px; }
.vela-favbar-btn svg { width: 20px; height: 20px; stroke-width: 1.5; }
.vela-favbar[data-reordering='1'] .vela-favbar-btn { cursor: grabbing; }
.vela-favbar-btn[data-reordering='1'] {
    background: ${t.active};
    color: ${t.fg.bright};
    outline: 1px solid ${t.accent};
    outline-offset: -1px;
    transition: none;
}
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
    private dragEndedAt = -Infinity;
    private readonly resizeObserver: ResizeObserver | null = null;

    /**
     * @param host   Where the bar can be dragged — the whole shell, so it can sit over any bar.
     * @param anchor The area it centers over until the user drags it (the chart grid).
     */
    constructor(
        private readonly host: HTMLElement,
        private readonly onArm: (type: DrawingTypeKey | null) => void,
        private readonly i18n: (() => Translator) | null = null,
        private readonly onReorder: ((types: DrawingTypeKey[]) => void) | null = null,
        private readonly anchor: HTMLElement = host,
    ) {
        const doc = host.ownerDocument;
        injectChromeStyles(STYLE_ID, CSS, doc);
        this.el = doc.createElement('div');
        this.el.className = 'vela-favbar';
        // Over the chart canvases and the shell's bars; under the drawing toolbar's flyouts (z 21+),
        // the overlay panels and the kit's menus and dialogs.
        this.el.style.zIndex = '12';
        this.el.setAttribute('role', 'toolbar');
        this.el.hidden = true;
        this.grip = doc.createElement('button');
        this.grip.type = 'button';
        this.grip.className = 'vela-favbar-grip';
        this.grip.setAttribute('aria-label', textOf(this.i18n?.() ?? null, TEXT.move));
        this.grip.appendChild(iconEl('grip', doc));
        this.grip.addEventListener('pointerdown', (e) => this.startDrag(e));
        host.appendChild(this.el);
        // The shell resizing (the window, a panel opening) or the bar growing must not leave it off-screen.
        if (typeof ResizeObserver !== 'undefined') {
            this.resizeObserver = new ResizeObserver(() => this.place());
            for (const el of new Set([host, anchor, this.el])) this.resizeObserver.observe(el);
        }
        this.render();
    }

    /** Press the grip and drag: the bar leaves its centered default and follows the pointer, kept inside the host. */
    private startDrag(e: PointerEvent): void {
        if (e.button !== 0) return;
        e.preventDefault();
        const hostRect = this.host.getBoundingClientRect();
        const rect = this.el.getBoundingClientRect();
        const grabX = e.clientX - rect.left;
        const grabY = e.clientY - rect.top;
        this.el.dataset.dragging = '1';
        const place = (clientX: number, clientY: number): void => this.moveTo(clientX - grabX - hostRect.left, clientY - grabY - hostRect.top);
        place(e.clientX, e.clientY);
        const move = (ev: PointerEvent): void => place(ev.clientX, ev.clientY);
        const up = (): void => {
            delete this.el.dataset.dragging;
            try {
                localStorage.setItem(POSITION_KEY, JSON.stringify({ left: parseFloat(this.el.style.left) || 0, top: parseFloat(this.el.style.top) || 0 }));
            } catch {
                /* storage blocked: the bar keeps its place until the page closes */
            }
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
            window.removeEventListener('pointercancel', up);
        };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
        window.addEventListener('pointercancel', up);
    }

    /** Press a tool and drag it sideways: it moves among its neighbours live, and the new
     *  order is reported once on release. A press that never travels stays a click. */
    private startReorder(e: PointerEvent, btn: HTMLButtonElement): void {
        if (e.button !== 0 || !this.onReorder) return;
        const startX = e.clientX;
        let dragging = false;
        const move = (ev: PointerEvent): void => {
            if (!dragging) {
                if (Math.abs(ev.clientX - startX) < DRAG_SLOP_PX) return;
                dragging = true;
                btn.dataset.reordering = '1';
                this.el.dataset.reordering = '1';
            }
            const before = this.buttons().find((b) => {
                if (b === btn) return false;
                const r = b.getBoundingClientRect();
                return ev.clientX < r.left + r.width / 2;
            });
            if (before) {
                if (btn.nextElementSibling !== before) this.el.insertBefore(btn, before);
            } else if (this.el.lastElementChild !== btn) {
                this.el.appendChild(btn);
            }
        };
        const up = (): void => {
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
            window.removeEventListener('pointercancel', up);
            if (!dragging) return;
            delete btn.dataset.reordering;
            delete this.el.dataset.reordering;
            this.dragEndedAt = performance.now();
            this.commitOrder();
        };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
        window.addEventListener('pointercancel', up);
    }

    /** Alt+Left/Right moves the focused tool one place — the keyboard twin of the drag. */
    private onToolKeydown(e: KeyboardEvent, btn: HTMLButtonElement): void {
        if (!e.altKey || !this.onReorder || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
        e.preventDefault();
        const sibling = e.key === 'ArrowLeft' ? btn.previousElementSibling : btn.nextElementSibling;
        if (!(sibling instanceof HTMLElement) || !sibling.classList.contains('vela-favbar-btn')) return;
        if (e.key === 'ArrowLeft') this.el.insertBefore(btn, sibling);
        else sibling.after(btn);
        btn.focus();
        this.commitOrder();
    }

    private buttons(): HTMLButtonElement[] {
        return [...this.el.querySelectorAll<HTMLButtonElement>('.vela-favbar-btn')];
    }

    private commitOrder(): void {
        const shown = this.buttons().map((b) => b.dataset.tool as DrawingTypeKey);
        // Starred tools this toolbar does not show keep their place after the shown ones.
        const next = [...shown, ...this.favorites.filter((type) => !shown.includes(type))];
        if (next.every((type, i) => type === this.favorites[i])) return;
        this.favorites = next;
        this.onReorder?.(next);
    }

    setDefinition(def: ToolbarDefinition): void {
        this.def = def;
        this.render();
    }

    /** The starred tools, in their saved order. */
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
        this.resizeObserver?.disconnect();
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
            b.setAttribute('aria-label', this.onReorder ? textOf(this.i18n?.() ?? null, TEXT.reorder, { tool: tool.label }) : tool.label);
            b.innerHTML = tool.icon;
            b.addEventListener('pointerdown', (e) => this.startReorder(e, b));
            b.addEventListener('keydown', (e) => this.onToolKeydown(e, b));
            b.addEventListener('click', () => {
                if (performance.now() - this.dragEndedAt < CLICK_AFTER_DRAG_MS) return;
                this.onArm(this.active === type ? null : type);
            });
            this.el.appendChild(b);
        }
        const wasHidden = this.el.hidden;
        this.el.hidden = this.el.childElementCount <= 1; // the grip alone is not a bar
        if (wasHidden && !this.el.hidden) this.place();
    }

    /** Back where the user last dragged it, else centered near the top of the anchor. */
    private place(): void {
        if (this.el.hidden || this.el.dataset.dragging) return;
        const saved = readPosition(POSITION_KEY);
        if (saved) return this.moveTo(saved.left, saved.top);
        const hostRect = this.host.getBoundingClientRect();
        const anchorRect = this.anchor.getBoundingClientRect();
        const inAnchor = readPosition(ANCHOR_POSITION_KEY) ?? { left: (anchorRect.width - this.el.offsetWidth) / 2, top: 8 };
        this.moveTo(anchorRect.left - hostRect.left + inAnchor.left, anchorRect.top - hostRect.top + inAnchor.top);
    }

    /** Host pixels, kept inside the host. */
    private moveTo(left: number, top: number): void {
        // A host not laid out yet (the shell still being built, a hidden tab) has no size to clamp to.
        const maxLeft = this.host.clientWidth ? this.host.clientWidth - this.el.offsetWidth : Infinity;
        const maxTop = this.host.clientHeight ? this.host.clientHeight - this.el.offsetHeight : Infinity;
        this.el.style.left = `${Math.max(0, Math.min(left, maxLeft))}px`;
        this.el.style.top = `${Math.max(0, Math.min(top, maxTop))}px`;
    }
}
