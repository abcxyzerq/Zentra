// Notifications as cards, stacked in the bottom corner over the chart: a status icon, the
// message, a dismiss button. Each hides on its own timer; several can show at once, newest
// at the bottom. One instance per widget.
import { injectChromeStyles } from '../ui/chromeStyles';
import { css } from '@luxalgo/vela-ui/css';
import { t } from '@luxalgo/vela-ui/t';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import type { Translator } from '../core/i18n/types';

type ToastType = 'info' | 'success' | 'error';

const DISMISS = msg('widget.toast.dismiss', 'Dismiss');
/** Cards on screen at once: an older one leaves when one more arrives. */
const MAX_CARDS = 4;
/** How long a card takes to fade out; it stays in the page that long after it is dismissed. */
const EXIT_MS = 160;
const ICON: Record<ToastType, string> = { info: 'info', success: 'check', error: 'close' };

const STYLE_ID = 'vela-widget-toast';
const CSS = css`@layer vela.chrome {

.vela-toasts {
    position: absolute;
    inset-inline-end: 12px;
    bottom: 34px; /* clear of the time axis */
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(320px, calc(100% - 24px));
    pointer-events: none;
}
.vela-toast {
    --_tone: ${t.accent};
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: start;
    gap: 10px;
    padding: 10px 8px 10px 12px;
    border-radius: ${t.radius.md};
    background: ${t.surface.elev};
    border: 1px solid ${t.border};
    color: ${t.fg.bright};
    font-size: ${t.fontSize.md};
    line-height: 1.4;
    box-shadow: ${t.shadow};
    pointer-events: auto;
    animation: vela-toast-in ${t.dur.med} ${t.ease} backwards;
    transition: opacity ${EXIT_MS}ms ease-out, translate ${EXIT_MS}ms ease-out;
}
.vela-toast[data-type='error'] { --_tone: ${t.danger}; }
.vela-toast[data-type='success'] { --_tone: ${t.profit}; }
.vela-toast[data-leaving] { opacity: 0; translate: 0 4px; }
.vela-toast-icon {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--_tone) 18%, transparent);
    color: var(--_tone);
    font-size: 12px;
}
.vela-toast-text {
    min-width: 0;
    padding-top: 1px;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    overflow: hidden;
}
.vela-toast-close {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: ${t.radius.sm};
    background: transparent;
    color: ${t.fg.muted};
    font-size: 12px;
    cursor: pointer;
}
.vela-toast-close:hover { background: ${t.hover}; color: ${t.fg.bright}; }
.vela-toast-close:focus-visible { outline: 2px solid ${t.focus}; outline-offset: -2px; }
@keyframes vela-toast-in { from { opacity: 0; translate: 0 8px; } }
@media (prefers-reduced-motion: reduce) {
    .vela-toast { animation: none; transition: none; }
}

}`;

interface Card {
    el: HTMLElement;
    message: string;
    type: ToastType;
    timer: ReturnType<typeof setTimeout> | null;
}

export class Toast {
    private readonly el: HTMLElement;
    private cards: Card[] = [];

    constructor(
        host: HTMLElement,
        private readonly i18n: () => Translator | null | undefined = () => null,
    ) {
        injectChromeStyles(STYLE_ID, CSS, host.ownerDocument);
        this.el = host.ownerDocument.createElement('div');
        this.el.className = 'vela-toasts';
        this.el.setAttribute('role', 'status');
        this.el.setAttribute('aria-live', 'polite');
        host.appendChild(this.el);
    }

    /** Show a message as a card; it hides after `ms` (0 = until dismissed, or `hide()`). A message
     *  already on screen restarts its timer instead of showing twice. */
    show(message: string, type: ToastType = 'info', ms = 3000): void {
        let card = this.cards.find((c) => c.message === message && c.type === type);
        if (!card) {
            card = { el: this.build(message, type), message, type, timer: null };
            card.el.querySelector('button')!.addEventListener('click', () => this.dismiss(card!));
            this.cards.push(card);
            this.el.appendChild(card.el);
            if (this.cards.length > MAX_CARDS) this.dismiss(this.cards[0]!);
        }
        if (card.timer) clearTimeout(card.timer);
        card.timer = ms > 0 ? setTimeout(() => this.dismiss(card), ms) : null;
    }

    /** Dismiss every card. */
    hide(): void {
        for (const card of [...this.cards]) this.dismiss(card);
    }

    destroy(): void {
        for (const card of this.cards) if (card.timer) clearTimeout(card.timer);
        this.cards = [];
        this.el.remove();
    }

    private build(message: string, type: ToastType): HTMLElement {
        const doc = this.el.ownerDocument;
        const card = doc.createElement('div');
        card.className = 'vela-toast';
        card.dataset.type = type;
        const icon = iconEl(ICON[type], doc);
        icon.classList.add('vela-toast-icon');
        const text = doc.createElement('div');
        text.className = 'vela-toast-text';
        text.textContent = message;
        const close = doc.createElement('button');
        close.type = 'button';
        close.className = 'vela-toast-close';
        close.setAttribute('aria-label', textOf(this.i18n(), DISMISS));
        close.appendChild(iconEl('close', doc));
        card.append(icon, text, close);
        return card;
    }

    private dismiss(card: Card): void {
        const at = this.cards.indexOf(card);
        if (at < 0) return;
        this.cards.splice(at, 1);
        if (card.timer) clearTimeout(card.timer);
        card.el.dataset.leaving = '';
        setTimeout(() => card.el.remove(), EXIT_MS);
    }
}
