// Indicator picker — a dialog over the widget's indicator manifest: toggle entries on/off
// (live add/remove on the current chart; state survives rebuilds via the widget).
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import type { MessageArgs, MessageLike, Translator } from '../core/i18n/types';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { injectChromeStyles } from '../ui/chromeStyles';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { css } from '@luxalgo/vela-ui/css';
import { t } from '@luxalgo/vela-ui/t';
import { createButton } from '@luxalgo/vela-ui/button';
import type { IndicatorPickerTabDescriptor, IndicatorPickerTabRow, WidgetContext } from './contributions';

export interface IndicatorRow {
    /** The name the picker shows, in the shell's language. */
    name: string;
    /** Other names search matches: the English name when {@link name} is a translation, and
     *  the short title (`RSI`) in both languages. A reader of any language still finds an
     *  indicator by the names its literature uses. */
    aliases?: readonly string[];
    language?: string;
    category?: string;
    /** Core-computed (native) indicator — accent styling + 'native' routing. */
    native?: boolean;
    /** Native type id (routing key for add/remove). */
    nativeType?: string;
    /** Beta badge (native catalog flag). */
    beta?: boolean;
}

const TEXT = {
    title: msg('widget.indicatorPicker.title', 'Indicators'),
    search: msg('widget.indicatorPicker.search', 'Search…'),
    beta: msg('widget.indicatorPicker.beta', 'beta'),
    remove: msg('widget.indicatorPicker.remove', 'Remove from chart'),
    onChart: msg('widget.indicatorPicker.onChart', 'On chart · {count}'),
    general: msg('widget.indicatorPicker.general', 'General'),
    noMatch: msg('widget.indicatorPicker.noMatch', 'No indicators match.'),
    empty: msg('widget.indicatorPicker.empty', 'No indicators in the manifest.'),
    builtinSection: msg('widget.indicatorPicker.builtinSection', 'Built-in'),
    builtinTab: msg('widget.indicatorPicker.builtinTab', 'Indicators'),
    favorite: msg('widget.indicatorPicker.favorite', 'Add to favorites'),
    favorites: msg('widget.indicatorPicker.favorites', 'Favorites'),
};

/** How a library row is starred: a native indicator by its type, a script one by its name. */
export const indicatorFavoriteKey = (r: IndicatorRow): string => r.nativeType ?? r.name;

/** The id of the picker's own tab (the library and the On chart card) among contributed ones. */
const BUILTIN_TAB = 'builtin';

/** The category of a row that declares none (an identity: the heading shows {@link TEXT.general}). */
const GENERAL = 'General';

const STYLE_ID = 'vela-widget-indpicker';
const CSS = css`@layer vela.chrome {

.vela-ip-searchrow {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    margin-bottom: ${t.space[2]};
    background: ${t.surface.elev};
    border: 1px solid ${t.border};
    border-radius: 8px;
}
.vela-ip-searchrow:focus-within { border-color: ${t.border.strong}; }
.vela-ip-searchrow .vela-icon { color: ${t.fg.muted}; }
.vela-ip-search { flex: 1; background: transparent; color: ${t.fg}; border: none; font-size: 14px; outline: none; }
.vela-ip-list { max-height: 50vh; overflow: auto; min-width: 380px; }
/* Mobile (fullscreen dialog): no width floor — 380px would overflow a phone —
   and no height cap; the fullscreen body owns the scrolling. */
[data-layout='mobile'] .vela-ip-list { min-width: 0; max-height: none; }
.vela-ip-group {
    color: ${t.fg.muted};
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding: 10px 4px 4px;
    border-bottom: 1px solid ${t.border};
    margin-bottom: 2px;
}
.vela-ip-oncard {
    background: ${t.surface.elev};
    border: 1px solid ${t.border};
    border-radius: 8px;
    padding: 6px 8px;
    margin-bottom: ${t.space[2]};
}
.vela-ip-oncard .vela-ip-group { border-bottom: none; padding-top: 2px; }
.vela-ip-row {
    display: flex;
    align-items: center;
    gap: ${t.space[2]};
    padding: 7px 6px;
    border-radius: ${t.radius.sm};
    cursor: pointer;
}
.vela-ip-row:hover { background: ${t.hover}; }
.vela-ip-name { flex: 1; font-weight: 600; color: ${t.fg.bright}; font-size: 13px; }
.vela-ip-badge {
    flex: none;
    padding: 1px 7px;
    border-radius: ${t.radius.sm};
    background: ${t.surface.elev};
    border: 1px solid ${t.border};
    color: ${t.accent};
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
}
.vela-ip-trash {
    all: unset;
    box-sizing: border-box;
    cursor: pointer;
    color: ${t.fg.muted};
    padding: 2px 4px;
    border-radius: ${t.radius.sm};
    font-size: ${t.fontSize.md};
}
.vela-ip-trash:hover { color: ${t.down}; background: ${t.hover}; }
.vela-ip-empty { padding: ${t.space[3]}; color: ${t.fg.muted}; text-align: center; }

/* With contributed tabs: a navigation beside the list, at a fixed height so a tab switch
   does not resize the dialog. */
.vela-ip-split[data-tabs]:where(:not([hidden])) { display: flex; gap: ${t.space[3]}; height: min(60vh, 520px); }
.vela-ip-split[data-tabs] .vela-ip-list { flex: 1; min-width: 0; max-height: none; }
.vela-ip-dialog:not([data-layout='mobile'] *):has(.vela-ip-split[data-tabs]) { width: min(92vw, 820px); max-width: min(92vw, 820px); }
.vela-ip-nav:where(:not([hidden])) { display: flex; flex-direction: column; gap: 2px; flex: none; width: 190px; overflow: auto; }
.vela-ip-nav-section {
    color: ${t.fg.muted};
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding: 10px 10px 4px;
}
.vela-ip-nav-section:first-child { padding-top: 2px; }
.vela-ip-tab {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: ${t.space[2]};
    padding: 8px 10px;
    border-radius: ${t.radius.md};
    cursor: pointer;
    color: ${t.fg};
    font-size: 13px;
}
.vela-ip-tab:hover { background: ${t.hover}; }
.vela-ip-tab:focus-visible { outline: 2px solid ${t.focus}; outline-offset: -2px; }
.vela-ip-tab[aria-current='true'] { background: ${t.surface.elev}; color: ${t.fg.bright}; font-weight: 600; }
.vela-ip-tab .vela-icon { font-size: 16px; }
.vela-ip-row[data-row]:focus-visible { outline: 2px solid ${t.focus}; outline-offset: -2px; }
.vela-ip-row[data-row] .vela-ip-name { font-weight: 500; }
/* The star and the actions show on the row under the pointer or the keys; a set star stays. */
.vela-ip-row:where(:not(:hover, :focus-within)) :is(.vela-ip-star:where(:not([data-pressed])), .vela-ip-action) { opacity: 0; }
@media (hover: none) { .vela-ip-row :is(.vela-ip-star, .vela-ip-action) { opacity: 1; } }
.vela-ip-empty-state:where(:not([hidden])) { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: ${t.space[2]}; height: 100%; text-align: center; padding: ${t.space[4]}; }
.vela-ip-empty-title { font-size: 15px; font-weight: 600; color: ${t.fg.bright}; }
.vela-ip-empty-text { color: ${t.fg.muted}; max-width: 360px; }
.vela-ip-empty-action { margin-top: ${t.space[2]}; }
[data-layout='mobile'] .vela-ip-split[data-tabs]:where(:not([hidden])) { flex-direction: column; height: auto; }
[data-layout='mobile'] .vela-ip-nav:where(:not([hidden])) { flex-direction: row; width: auto; overflow-x: auto; }
[data-layout='mobile'] .vela-ip-nav-section { display: none; }
[data-layout='mobile'] .vela-ip-split[data-tabs] .vela-ip-list { min-width: 0; }

}`;

export interface IndicatorPickerOptions {
    /** The manifest library — clicking a row ADDS an instance (repeatable). */
    library: () => readonly IndicatorRow[];
    /** The live instances on the chart — the trash removes one. */
    onChart: () => readonly IndicatorRow[];
    onAdd: (libraryIndex: number) => void;
    onRemove: (instanceIndex: number) => void;
    onOpenChange?: (open: boolean) => void;
    host?: HTMLElement;
    /** The shell's translator. Absent: English. */
    i18n?: Translator;
    /** Contributed tabs, read on every render. Used only with {@link context}. */
    tabs?: () => readonly IndicatorPickerTabDescriptor[];
    /** The shell's context, rebuilt for every tab callback. */
    context?: () => WidgetContext;
    /** The starred library rows, by {@link indicatorFavoriteKey}, listed first under Favorites.
     *  With {@link onFavorite}, every library row carries a star. */
    favorites?: () => readonly string[];
    onFavorite?: (key: string, on: boolean) => void;
}

export class IndicatorPicker {
    private readonly dialog: Dialog;
    private readonly list: HTMLElement;
    private readonly search: HTMLInputElement;
    private readonly opts: IndicatorPickerOptions;
    private readonly nav: HTMLElement;
    private readonly split: HTMLElement;
    private isOpen = false;
    /** The tab shown, kept across opens; null until the first render. */
    private tab: string | null = null;
    private unsubscribe: Array<() => void> = [];

    constructor(opts: IndicatorPickerOptions) {
        this.opts = opts;
        const doc = (opts.host ?? document.body).ownerDocument;
        injectChromeStyles(STYLE_ID, CSS, doc);
        this.search = doc.createElement('input');
        this.search.className = 'vela-ip-search';
        this.search.placeholder = this.t(TEXT.search);
        this.search.spellcheck = false;
        this.search.addEventListener('input', () => this.refresh());
        const searchRow = doc.createElement('div');
        searchRow.className = 'vela-ip-searchrow';
        searchRow.append(iconEl('search', doc), this.search);
        this.list = doc.createElement('div');
        this.list.className = 'vela-ip-list';
        this.nav = doc.createElement('nav');
        this.nav.className = 'vela-ip-nav';
        this.split = doc.createElement('div');
        this.split.className = 'vela-ip-split';
        this.split.append(this.list);
        this.dialog = new Dialog({
            title: this.t(TEXT.title),
            host: opts.host,
            className: 'vela-ip-dialog',
            draggable: true,
            closeOnInteractOutside: true,
            // The picker adds/removes indicators live — keep the chart undimmed behind it.
            content: (body) => body.append(searchRow, this.split),
            onOpenChange: (open) => {
                this.isOpen = open;
                for (const off of this.unsubscribe.splice(0)) off();
                if (open) {
                    this.search.value = '';
                    this.relabel();
                    const ctx = this.opts.context?.();
                    if (ctx) for (const tab of this.tabs()) if (tab.subscribe) this.unsubscribe.push(tab.subscribe(ctx, () => this.sync()));
                    this.refresh();
                    // Desktop only: focusing the search on a touch device would pop the
                    // on-screen keyboard over the just-opened fullscreen picker.
                    if (!this.search.closest('[data-layout="mobile"]')) setTimeout(() => this.search.focus(), 0);
                }
                opts.onOpenChange?.(open);
            },
        });
        this.nav.addEventListener('click', (e) => {
            const tab = (e.target as HTMLElement).closest<HTMLElement>('[data-tab]');
            if (!tab) return;
            this.tab = tab.dataset.tab!;
            this.refresh();
        });
        this.list.addEventListener('keydown', (e) => {
            const row = (e.target as HTMLElement).closest<HTMLElement>('.vela-ip-row[data-row]');
            if (!row || e.target !== row || (e.key !== 'Enter' && e.key !== ' ')) return;
            e.preventDefault();
            row.click();
        });
        this.list.addEventListener('click', (e) => {
            const target = e.target as HTMLElement;
            // The star and the action buttons run their own callbacks.
            if (target.closest('.vela-ip-star, .vela-ip-action, .vela-ip-empty-action')) return;
            const trash = target.closest<HTMLElement>('.vela-ip-trash');
            const row = target.closest<HTMLElement>('.vela-ip-row');
            if (!row) return;
            if (row.dataset.row !== undefined) {
                const tab = this.activeTab();
                const ctx = this.opts.context?.();
                if (tab && ctx) tab.onSelect(ctx, row.dataset.row);
            } else if (trash) {
                this.opts.onRemove(Number(row.dataset.instance));
            } else if (row.dataset.library !== undefined) {
                this.opts.onAdd(Number(row.dataset.library));
            }
            this.refresh();
        });
    }

    open(): void {
        this.dialog.show();
    }

    /** The dialog's fixed text in the shell's language, re-read on every open. */
    relabel(): void {
        this.dialog.titleEl.textContent = this.t(TEXT.title);
        this.search.placeholder = this.t(TEXT.search);
    }

    private t(text: MessageLike, values?: MessageArgs): string {
        return textOf(this.opts.i18n, text, values);
    }

    /** Re-render the lists if the dialog is open (async catalog updates land late). */
    sync(): void {
        if (this.isOpen) this.refresh();
    }

    close(): void {
        this.dialog.hide();
    }

    destroy(): void {
        this.dialog.destroy();
    }

    /** The contributed tabs, when the shell gave a context to call them with. */
    private tabs(): readonly IndicatorPickerTabDescriptor[] {
        return this.opts.context ? (this.opts.tabs?.() ?? []).filter((tab) => tab.id !== BUILTIN_TAB) : [];
    }

    private activeTab(): IndicatorPickerTabDescriptor | undefined {
        return this.tabs().find((tab) => tab.id === this.tab);
    }

    /** The navigation: contributed tabs under their sections, then the built-in tab. */
    private renderNav(tabs: readonly IndicatorPickerTabDescriptor[]): void {
        const doc = this.nav.ownerDocument;
        const tabEl = (id: string, title: string, icon?: string): HTMLElement => {
            const b = doc.createElement('button');
            b.type = 'button';
            b.className = 'vela-ip-tab';
            b.dataset.tab = id;
            b.setAttribute('aria-current', String(id === this.tab));
            if (icon) b.append(iconEl(icon, doc));
            b.append(title);
            return b;
        };
        const heading = (text: string): HTMLElement => {
            const h = doc.createElement('div');
            h.className = 'vela-ip-nav-section';
            h.textContent = text;
            return h;
        };
        const sections = new Map<string, IndicatorPickerTabDescriptor[]>();
        for (const tab of tabs) {
            const key = tab.section ? this.t(tab.section) : '';
            sections.set(key, [...(sections.get(key) ?? []), tab]);
        }
        this.nav.replaceChildren();
        for (const [section, list] of sections) {
            if (section) this.nav.append(heading(section));
            for (const tab of list) this.nav.append(tabEl(tab.id, this.t(tab.title), tab.icon));
        }
        this.nav.append(heading(this.t(TEXT.builtinSection)), tabEl(BUILTIN_TAB, this.t(TEXT.builtinTab), 'indicators'));
    }

    /** A contributed tab's rows: favorites first, then by name. */
    private renderTab(tab: IndicatorPickerTabDescriptor, ctx: WidgetContext, match: (names: readonly string[]) => boolean): void {
        const doc = this.list.ownerDocument;
        const all = tab.rows(ctx);
        const rows = all.filter((r) => match([r.name])).sort((a, b) => Number(!!b.favorite) - Number(!!a.favorite) || a.name.localeCompare(b.name));
        const rowEl = (r: IndicatorPickerTabRow): HTMLElement => {
            const row = doc.createElement('div');
            row.className = 'vela-ip-row';
            row.dataset.row = r.id;
            row.tabIndex = 0;
            if (tab.onFavorite) {
                const star = createButton({
                    variant: 'favorite',
                    size: 'icon-xs',
                    label: this.t(TEXT.favorite),
                    pressed: !!r.favorite,
                    className: 'vela-ip-star',
                    onPressedChange: (on) => {
                        const now = this.opts.context?.();
                        if (now) tab.onFavorite?.(now, r.id, on);
                        this.refresh();
                    },
                });
                row.append(star.el);
            }
            const name = doc.createElement('span');
            name.className = 'vela-ip-name';
            name.textContent = r.name;
            row.append(name);
            if (r.badge) {
                const badge = doc.createElement('span');
                badge.className = 'vela-ip-badge';
                badge.textContent = r.badge;
                row.append(badge);
            }
            for (const action of tab.actions ?? []) {
                const title = this.t(action.title);
                const button = createButton({
                    variant: 'ghost',
                    size: 'icon-xs',
                    icon: action.icon,
                    label: title,
                    className: 'vela-ip-action',
                    onClick: () => {
                        const now = this.opts.context?.();
                        if (now) tab.onAction?.(now, r.id, action.id);
                        if (action.closes) this.close();
                        else this.refresh();
                    },
                });
                button.el.dataset.action = action.id;
                button.el.title = title;
                row.append(button.el);
            }
            return row;
        };
        if (!all.length && tab.empty) {
            const { empty } = tab;
            const box = doc.createElement('div');
            box.className = 'vela-ip-empty-state';
            const title = doc.createElement('div');
            title.className = 'vela-ip-empty-title';
            title.textContent = this.t(empty.title);
            box.append(title);
            if (empty.text) {
                const text = doc.createElement('div');
                text.className = 'vela-ip-empty-text';
                text.textContent = this.t(empty.text);
                box.append(text);
            }
            if (empty.action) {
                const { action } = empty;
                const button = createButton({
                    text: this.t(action.label),
                    size: 'sm',
                    className: 'vela-ip-empty-action',
                    onClick: () => {
                        const now = this.opts.context?.();
                        if (now) action.run(now);
                        this.close();
                    },
                });
                box.append(button.el);
            }
            this.list.append(box);
            return;
        }
        if (!rows.length) {
            const none = doc.createElement('div');
            none.className = 'vela-ip-empty';
            none.textContent = this.t(TEXT.noMatch);
            this.list.append(none);
            return;
        }
        for (const r of rows) this.list.append(rowEl(r));
    }

    private refresh(): void {
        const doc = this.list.ownerDocument;
        const raw = this.search.value.trim();
        const locale = this.opts.i18n?.locale;
        const lower = (s: string): string => {
            try {
                return s.toLocaleLowerCase(locale);
            } catch {
                return s.toLowerCase();
            }
        };
        // A row matches by its shown name or by any of its aliases. Text folds by the reader's
        // casing rules and by the default ones, so a Latin name typed under Turkish rules
        // (where `I` lowers to `ı`) still matches.
        const q = lower(raw);
        const qPlain = raw.toLowerCase();
        const library = this.opts.library();
        const instances = this.opts.onChart();
        const favs = this.opts.favorites?.() ?? [];
        this.list.replaceChildren();
        const matchNames = (names: readonly string[]): boolean => !raw || names.some((n) => lower(n).includes(q) || n.toLowerCase().includes(qPlain));
        const match = (r: IndicatorRow): boolean => matchNames([r.name, ...(r.aliases ?? [])]);

        const tabs = this.tabs();
        if (!this.tab || (this.tab !== BUILTIN_TAB && !tabs.some((tab) => tab.id === this.tab))) this.tab = tabs[0]?.id ?? BUILTIN_TAB;
        this.split.toggleAttribute('data-tabs', tabs.length > 0);
        if (tabs.length) {
            this.renderNav(tabs);
            if (this.nav.parentElement !== this.split) this.split.prepend(this.nav);
        } else this.nav.remove();
        const tab = this.activeTab();
        const ctx = this.opts.context?.();
        if (tab && ctx) {
            this.renderTab(tab, ctx, matchNames);
            return;
        }

        const rowEl = (r: IndicatorRow, opts: { library?: number; instance?: number }): HTMLElement => {
            const row = doc.createElement('div');
            row.className = 'vela-ip-row';
            if (opts.library !== undefined) row.dataset.library = String(opts.library);
            if (opts.instance !== undefined) row.dataset.instance = String(opts.instance);
            if (r.native) row.dataset.native = '1';
            const onFavorite = this.opts.onFavorite;
            if (opts.library !== undefined && onFavorite) {
                const key = indicatorFavoriteKey(r);
                const star = createButton({
                    variant: 'favorite',
                    size: 'icon-xs',
                    label: this.t(TEXT.favorite),
                    pressed: favs.includes(key),
                    className: 'vela-ip-star',
                    onPressedChange: (on) => {
                        onFavorite(key, on);
                        this.refresh();
                    },
                });
                row.append(star.el);
            }
            const name = doc.createElement('span');
            name.className = 'vela-ip-name';
            name.textContent = r.name;
            row.appendChild(name);
            if (r.beta) {
                const beta = doc.createElement('span');
                beta.className = 'vela-ip-badge';
                beta.textContent = this.t(TEXT.beta);
                row.appendChild(beta);
            }
            if (opts.instance !== undefined) {
                const badgeText = r.native ? 'vela' : r.language;
                if (badgeText) {
                    const badge = doc.createElement('span');
                    badge.className = 'vela-ip-badge';
                    badge.textContent = badgeText;
                    row.appendChild(badge);
                }
                const trash = doc.createElement('button');
                trash.className = 'vela-ip-trash';
                trash.appendChild(iconEl('trash', doc));
                trash.title = this.t(TEXT.remove);
                row.appendChild(trash);
            }
            return row;
        };

        // "ON CHART · n" — every live instance (the same script may appear several times).
        const onChart = instances.map((r, i) => [r, i] as const).filter(([r]) => match(r));
        if (onChart.length) {
            const card = doc.createElement('div');
            card.className = 'vela-ip-oncard';
            const title = doc.createElement('div');
            title.className = 'vela-ip-group';
            title.textContent = this.t(TEXT.onChart, { count: onChart.length });
            card.appendChild(title);
            for (const [r, i] of onChart) card.appendChild(rowEl(r, { instance: i }));
            this.list.appendChild(card);
        }

        // The starred rows, in the order they were starred; they stay in their category too.
        const starred = favs.flatMap((key) => {
            const i = library.findIndex((r) => indicatorFavoriteKey(r) === key);
            return i >= 0 && match(library[i]!) ? [[library[i]!, i] as const] : [];
        });
        if (starred.length) {
            const title = doc.createElement('div');
            title.className = 'vela-ip-group';
            title.textContent = this.t(TEXT.favorites);
            this.list.appendChild(title);
            for (const [r, i] of starred) this.list.appendChild(rowEl(r, { library: i }));
        }

        // The library, grouped by category — clicking ADDS an instance (repeatable). Rows
        // without a category join "General", which the picker names in the shell's language.
        const byCat = new Map<string, Array<readonly [IndicatorRow, number]>>();
        library.forEach((r, i) => {
            if (!match(r)) return;
            const cat = r.category ?? GENERAL;
            const bucket = byCat.get(cat) ?? [];
            bucket.push([r, i] as const);
            byCat.set(cat, bucket);
        });
        for (const [cat, bucket] of byCat) {
            const title = doc.createElement('div');
            title.className = 'vela-ip-group';
            title.textContent = cat === GENERAL ? this.t(TEXT.general) : cat;
            this.list.appendChild(title);
            for (const [r, i] of bucket) this.list.appendChild(rowEl(r, { library: i }));
        }
        if (!onChart.length && byCat.size === 0) {
            const empty = doc.createElement('div');
            empty.className = 'vela-ip-empty';
            empty.textContent = this.t(library.length ? TEXT.noMatch : TEXT.empty);
            this.list.appendChild(empty);
        }
    }
}
