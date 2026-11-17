import type { WorkspaceStorage } from '../src/workspace';

interface Tauri {
    core: { invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
}

/** The bridge the desktop shell injects (`withGlobalTauri`); absent in a plain browser. */
const tauri = (): Tauri | undefined => (globalThis as { __TAURI__?: Tauri }).__TAURI__;

/**
 * The chart preset — layout, symbol, timeframe, indicators, drawings, favorites, settings —
 * stored in a file in the app's data folder, so it survives a restart however the window was
 * closed. The webview's own storage is only a fallback (a plain browser, or a failed write) and
 * the source a first run migrates from.
 *
 * Loaded before the workspace is built, so the chart opens exactly as it was left and never
 * flashes the defaults first.
 */
export async function loadPresetStorage(key: string): Promise<WorkspaceStorage> {
    const invoke = tauri()?.core.invoke;
    let saved: string | null = null;
    // A file that exists but cannot be read (locked, not UTF-8) must not be overwritten by
    // this session's state: it is the user's preset, and the next launch may read it fine.
    let fileUnreadable = false;
    if (invoke) {
        try {
            saved = await invoke<string | null>('read_preset', { key });
        } catch {
            fileUnreadable = true;
        }
    }
    if (saved == null) {
        try {
            saved = localStorage.getItem(key);
        } catch {
            saved = null;
        }
    }
    let current = saved;
    return {
        get: () => current,
        set: (_key, value) => {
            current = value;
            if (invoke && !fileUnreadable) {
                // shortcut: a failed file write falls back to local storage, so the preset is at worst as durable as before.
                return invoke<void>('write_preset', { key, value }).catch(() => {
                    try {
                        localStorage.setItem(key, value);
                    } catch {
                        /* storage blocked: the preset lasts until the app closes */
                    }
                });
            }
            try {
                localStorage.setItem(key, value);
            } catch {
                /* storage blocked */
            }
        },
    };
}

/** Delete a saved preset: its file, and the copy the webview's own storage may hold. */
export async function removePreset(key: string): Promise<void> {
    try {
        localStorage.removeItem(key);
    } catch {
        /* storage blocked */
    }
    await tauri()?.core.invoke<void>('remove_preset', { key }).catch(() => undefined);
}
