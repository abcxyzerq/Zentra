// Indicator templates in the top bar: the menu beside the Indicators button (save, the saved
// templates, delete) and the dialog that names a new one. The workspace owns the templates.
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import type { Translator } from '../core/i18n/types';
import type { MenuItemDescriptor } from '@luxalgo/vela-ui/dropdown-menu';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { createInput } from '@luxalgo/vela-ui/input';
import { createButton } from '@luxalgo/vela-ui/button';
import { t } from '@luxalgo/vela-ui/t';

const NAME_MAX = 60;

export const TEMPLATE_TEXT = {
    menu: msg('widget.indicatorTemplates.menu', 'Indicator templates'),
    save: msg('widget.indicatorTemplates.save', 'Save indicator template…'),
    empty: msg('widget.indicatorTemplates.empty', 'No saved templates'),
    delete: msg('widget.indicatorTemplates.delete', 'Delete template'),
    title: msg('widget.indicatorTemplates.title', 'Save indicator template'),
    name: msg('widget.indicatorTemplates.name', 'Template name'),
    replaces: msg('widget.indicatorTemplates.replaces', 'A template with this name will be replaced.'),
    cancel: msg('widget.indicatorTemplates.cancel', 'Cancel'),
    confirm: msg('widget.indicatorTemplates.confirm', 'Save'),
};

/** The menu rows: save, then each template (`apply:<name>`), then a Delete submenu (`delete:<name>`). */
export function indicatorTemplateItems(names: readonly string[], i18n: Translator | null): MenuItemDescriptor[] {
    const items: MenuItemDescriptor[] = [{ id: 'save', label: textOf(i18n, TEMPLATE_TEXT.save) }];
    if (names.length === 0) return [...items, { id: 'empty', label: textOf(i18n, TEMPLATE_TEXT.empty), disabled: true, separatorBefore: true }];
    names.forEach((name, i) => items.push({ id: `apply:${name}`, label: name, separatorBefore: i === 0 }));
    items.push({ id: 'delete', label: textOf(i18n, TEMPLATE_TEXT.delete), separatorBefore: true, submenu: names.map((name) => ({ id: `delete:${name}`, label: name })) });
    return items;
}

export interface TemplateNameOptions {
    host: HTMLElement;
    i18n: Translator | null;
    /** The saved names: typing one says it will be replaced. */
    existing: readonly string[];
    onSave: (name: string) => void;
    onOpenChange?: (open: boolean) => void;
}

/** Ask for a template name in a small modal; Save (or Enter) with a non-blank name calls `onSave`. */
export function askIndicatorTemplateName(opts: TemplateNameOptions): void {
    const say = (m: typeof TEMPLATE_TEXT.title): string => textOf(opts.i18n, m);
    const doc = opts.host.ownerDocument;
    const field = createInput({ placeholder: say(TEMPLATE_TEXT.name), fill: true });
    field.input.maxLength = NAME_MAX;
    field.input.setAttribute('aria-label', say(TEMPLATE_TEXT.name));
    const note = doc.createElement('div');
    note.style.cssText = `font-size:12px;color:${t.fg.muted};min-height:16px;`;
    const body = doc.createElement('div');
    body.dataset.velaTemplateName = '';
    body.style.cssText = 'display:flex;flex-direction:column;gap:8px;min-width:300px;';
    body.append(field.el, note);
    const submit = (): void => {
        const name = field.input.value.trim();
        if (!name) return field.input.focus();
        dialog.hide();
        opts.onSave(name);
    };
    const dialog: Dialog = new Dialog({
        host: opts.host,
        title: say(TEMPLATE_TEXT.title),
        modal: true,
        initialFocusEl: () => field.input,
        content: body,
        footer: (foot) => {
            foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
            foot.append(
                createButton({ text: say(TEMPLATE_TEXT.cancel), variant: 'ghost', onClick: () => dialog.hide() }).el,
                createButton({ text: say(TEMPLATE_TEXT.confirm), onClick: submit }).el,
            );
        },
        onOpenChange: (open) => {
            opts.onOpenChange?.(open);
            if (!open) queueMicrotask(() => dialog.destroy());
        },
    });
    field.input.addEventListener('input', () => {
        note.textContent = opts.existing.includes(field.input.value.trim()) ? say(TEMPLATE_TEXT.replaces) : '';
    });
    field.input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') submit();
    });
    dialog.show();
}
