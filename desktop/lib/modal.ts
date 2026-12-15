import { Dialog } from '@luxalgo/vela-ui/dialog';
import { createButton } from '@luxalgo/vela-ui/button';

/** A small modal with a body and Cancel / confirm buttons; torn down on close, after `onClose`. */
export function modal(
    host: HTMLElement,
    title: string,
    body: Node[],
    confirm: { text: string; destructive?: boolean; run: () => boolean | void; onClose?: () => void },
): { dialog: Dialog; submit: () => void } {
    let dialog: Dialog | null = null;
    const submit = (): void => {
        if (confirm.run() !== false) dialog?.hide();
    };
    dialog = new Dialog({
        host,
        title,
        // A modal machine locks pointer events on the body, so a select list portaled out of
        // the body never takes its click; the backdrop still blocks the page.
        modal: false,
        content: (el) => {
            el.style.cssText = 'display:flex;flex-direction:column;gap:8px;min-width:300px;';
            el.append(...body);
        },
        footer: (foot) => {
            foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
            foot.append(
                createButton({ text: 'Cancel', variant: 'ghost', onClick: () => dialog?.hide() }).el,
                createButton({ text: confirm.text, variant: confirm.destructive ? 'destructive' : 'default', onClick: submit }).el,
            );
        },
        onOpenChange: (open) => {
            if (!open) {
                confirm.onClose?.();
                queueMicrotask(() => dialog?.destroy());
            }
        },
    });
    dialog.show();
    return { dialog, submit };
}
