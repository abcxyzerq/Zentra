import { tauri } from './tauri';

/**
 * Shows a system notification: the desktop shell's, or in a plain browser the page's own once
 * the user allows it. Failures are silent: an in-app toast says the same thing.
 */
export function notifySystem(title: string, body: string): void {
    const shell = tauri();
    if (shell) {
        void shell.core.invoke('notify', { title, body }).catch(() => {});
        return;
    }
    if (typeof Notification === 'undefined') return;
    const show = (): void => void new Notification(title, { body });
    if (Notification.permission === 'granted') show();
    else if (Notification.permission === 'default') void Notification.requestPermission().then((p) => p === 'granted' && show());
}
