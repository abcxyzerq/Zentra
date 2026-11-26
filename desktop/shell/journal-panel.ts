import { registerIcon, registerSidePanel } from '../../src/plugin';
import { injectStyles } from '../../src/ui';
import { attrs, el } from '../lib/dom';
import { tauri } from '../lib/tauri';

const STYLE = `
.vela-journal { position:relative; height:100%; background:var(--vela-surface); }
.vela-journal iframe { display:block; width:100%; height:100%; border:0; background:#1e1e1e; }
.vela-journal-note { position:absolute; inset:0; flex-direction:column; align-items:center; justify-content:center; gap:10px; padding:24px; text-align:center; font:13px/1.5 var(--vela-font, sans-serif); color:var(--vela-fg-muted); }
.vela-journal-note:where(:not([hidden])) { display:flex; }
.vela-journal-note button { font:inherit; color:var(--vela-fg-bright); background:var(--vela-surface-elev); border:1px solid var(--vela-border); border-radius:var(--vela-radius-md, 6px); padding:5px 12px; cursor:pointer; }
.vela-journal-note button:hover { background:var(--vela-hover); }
`;

/**
 * Where the journal is: the server Zentra starts for it, or — in the browser preview of the
 * desktop app, which has no shell to start one — `VITE_JOURNAL_URL`.
 */
async function journalUrl(): Promise<string> {
    const shell = tauri();
    if (shell) return shell.core.invoke<string>('journal_url');
    const preview = import.meta.env.VITE_JOURNAL_URL as string | undefined;
    if (preview) return preview;
    throw new Error('The journal runs in the Zentra app. In a browser preview, set VITE_JOURNAL_URL to a running journal.');
}

/**
 * Zentra Journal in the right rail: its button opens the journal over the charts, and the
 * header's restore button docks it as a column beside them. The journal loads the first time
 * the panel opens and stays loaded, so reopening it is instant.
 */
export function registerJournalPanel(): void {
    registerIcon(
        'desktop-journal',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 2.5h7a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-7z"/><path d="M5.5 2.5v11M7.5 5.5h2M7.5 7.5h2"/><path d="M13.5 4.5v6"/></svg>',
    );
    registerSidePanel({
        id: 'desktop.journal',
        title: 'Journal',
        icon: 'desktop-journal',
        placement: 'column',
        maximizable: true,
        width: 960,
        resizable: true,
        minWidth: 420,
        mount(_ctx, body, header) {
            injectStyles('vela-journal-style', STYLE);
            const note = attrs(el('div', 'vela-journal-note'), { role: 'status' });
            const root = el('div', 'vela-journal', note);
            body.append(root);
            let frame: HTMLIFrameElement | null = null;
            let loading = false;

            const show = (text: string, retry = false): void => {
                note.hidden = false;
                note.replaceChildren(text);
                if (retry) {
                    const again = el('button', { type: 'button' }, 'Try again');
                    again.addEventListener('click', () => void load());
                    note.append(again);
                }
            };
            const load = async (): Promise<void> => {
                if (frame || loading) return;
                loading = true;
                show('Starting the journal…');
                try {
                    const url = await journalUrl();
                    frame = el('iframe', { title: 'Zentra Journal', src: url });
                    frame.addEventListener('load', () => (note.hidden = true), { once: true });
                    root.prepend(frame);
                } catch (error) {
                    show(error instanceof Error ? error.message : String(error), true);
                } finally {
                    loading = false;
                }
            };

            return {
                onOpen() {
                    // The journal is a full screen of its own: it opens over the charts.
                    if (!header.maximized) header.setMaximized(true);
                    void load();
                },
                destroy() {
                    frame?.remove();
                    root.remove();
                },
            };
        },
    });
}
