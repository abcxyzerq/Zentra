// Notifications as cards, stacked in the bottom corner over the chart: a tinted status band, the
// message, a dismiss button. Each hides on its own timer; several can show at once, newest
// at the bottom. One instance per widget.
import { injectChromeStyles } from '../ui/chromeStyles';
import { css } from '@luxalgo/vela-ui/css';
import { t } from '@luxalgo/vela-ui/t';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import type { Translator } from '../core/i18n/types';
import { baseOf, tickerIconEl } from './symbol-icon';

type ToastType = 'info' | 'success' | 'error';

/**
 * A notice with parts, laid out on two lines: the title and the symbol it concerns, then a
 * tag tinted for a buy or a sell and the rest of the detail, such as
 * `{ title: 'Stop loss modified on', symbol: 'EURUSD', tag: { text: 'Sell 1', side: 'sell' }, detail: 'at 1.08410' }`.
 */
export interface ToastNotice {
    title: string;
    /** Shown as a chip after the title, with the symbol's icon. */
    symbol?: string;
    /** Opens the second line. */
    tag?: { text: string; side: 'buy' | 'sell' };
    /** The rest of the second line. */
    detail?: string;
}

/** What a toast shows: a line of text, or a {@link ToastNotice}. */
export type ToastContent = string | ToastNotice;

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
    width: min(340px, calc(100% - 24px));
    pointer-events: none;
}
.vela-toast {
    --_tone: ${t.accent};
    display: grid;
    grid-template-columns: 44px 1fr auto;
    align-items: start;
    gap: 12px;
    padding-inline-end: 8px;
    border-radius: ${t.radius.lg};
    overflow: hidden;
    background: ${t.surface.elev};
    border: 1px solid ${t.border.soft};
    color: ${t.fg.bright};
    font-size: ${t.fontSize.lg};
    font-weight: 500;
    line-height: 1.45;
    box-shadow: ${t.shadow.dialog};
    pointer-events: auto;
    animation: vela-toast-in ${t.dur.med} ${t.ease} backwards;
    transition: opacity ${EXIT_MS}ms ease-out, translate ${EXIT_MS}ms ease-out;
}
.vela-toast[data-type='error'] { --_tone: ${t.danger}; }
.vela-toast[data-type='success'] { --_tone: ${t.profit}; }
.vela-toast[data-leaving] { opacity: 0; translate: 0 4px; }
/* A tinted band down the card's leading edge, its status icon centered in it. */
.vela-toast-mark {
    align-self: stretch;
    display: grid;
    place-items: center;
    min-height: 52px;
    background: color-mix(in srgb, var(--_tone) 12%, transparent);
}
.vela-toast-icon {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--_tone);
    color: ${t.surface.elev}; /* the glyph reads as a cut-out of the card */
    font-size: 12px;
}
.vela-toast-text {
    min-width: 0;
    padding-block: 14px;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    overflow: hidden;
}
.vela-toast-text:has(> .vela-toast-line) { display: block; }
.vela-toast-line { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.vela-toast-line + .vela-toast-line { margin-top: 8px; }
.vela-toast-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 10px 2px 3px;
    border-radius: ${t.radius.lg};
    background: ${t.hover};
    font-weight: 500;
}
.vela-toast-chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    overflow: hidden;
    color: ${t.fg.onFill};
    font-size: 9px;
    font-weight: 700;
}
.vela-toast-tag {
    --_side: ${t.up};
    padding: 1px 8px;
    border-radius: ${t.radius.sm};
    background: color-mix(in srgb, var(--_side) 14%, transparent);
    color: var(--_side);
    font-weight: 600;
}
.vela-toast-tag[data-side='sell'] { --_side: ${t.down}; }
.vela-toast-close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    margin-top: 11px;
    padding: 0;
    border: 0;
    border-radius: ${t.radius.sm};
    background: transparent;
    color: ${t.fg};
    font-size: 14px;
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
    /** Tells a repeat of the same content. */
    key: string;
    type: ToastType;
    timer: ReturnType<typeof setTimeout> | null;
}

export class Toast {
    private readonly el: HTMLElement;
    private cards: Card[] = [];

    constructor(
        host: HTMLElement,
        private readonly i18n: () => Translator | null | undefined = () => null,
        /** A notice's symbol icon URL; none shows its initials. */
        private readonly iconFor: (symbol: string) => string | undefined = () => undefined,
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
    show(content: ToastContent, type: ToastType = 'info', ms = 3000): void {
        const key = typeof content === 'string' ? content : JSON.stringify(content);
        let card = this.cards.find((c) => c.key === key && c.type === type);
        if (!card) {
            card = { el: this.build(content, type), key, type, timer: null };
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

    private build(content: ToastContent, type: ToastType): HTMLElement {
        const doc = this.el.ownerDocument;
        const card = doc.createElement('div');
        card.className = 'vela-toast';
        card.dataset.type = type;
        const mark = doc.createElement('span');
        mark.className = 'vela-toast-mark';
        const icon = iconEl(ICON[type], doc);
        icon.classList.add('vela-toast-icon');
        mark.appendChild(icon);
        const text = doc.createElement('div');
        text.className = 'vela-toast-text';
        if (typeof content === 'string') text.textContent = content;
        else text.append(...this.lines(content));
        const close = doc.createElement('button');
        close.type = 'button';
        close.className = 'vela-toast-close';
        close.setAttribute('aria-label', textOf(this.i18n(), DISMISS));
        close.appendChild(iconEl('close', doc));
        card.append(mark, text, close);
        return card;
    }

    private lines(n: ToastNotice): HTMLElement[] {
        const doc = this.el.ownerDocument;
        const span = (className: string, text: string): HTMLElement => {
            const s = doc.createElement('span');
            s.className = className;
            s.textContent = text;
            return s;
        };
        const head = doc.createElement('div');
        head.className = 'vela-toast-line';
        head.append(n.title);
        if (n.symbol) {
            const chip = span('vela-toast-chip', n.symbol);
            chip.prepend(tickerIconEl(doc, baseOf({ ticker: n.symbol, description: '' }), n.symbol, 'vela-toast-chip-icon', this.iconFor(n.symbol)));
            head.append(chip);
        }
        if (!n.tag && !n.detail) return [head];
        const sub = doc.createElement('div');
        sub.className = 'vela-toast-line';
        if (n.tag) {
            const tag = span('vela-toast-tag', n.tag.text);
            tag.dataset.side = n.tag.side;
            sub.append(tag);
        }
        if (n.detail) sub.append(n.detail);
        return [head, sub];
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
