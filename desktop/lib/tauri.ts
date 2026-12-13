/** The app window, as the shell's window API exposes it. */
export interface TauriWindow {
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    close(): Promise<void>;
    isMaximized(): Promise<boolean>;
    onResized(handler: () => void): Promise<() => void>;
    /** A system backdrop behind the window's transparent parts; `color` tints it, RGBA 0-255. */
    setEffects(effects: { effects: string[]; color?: [number, number, number, number] }): Promise<void>;
    clearEffects(): Promise<void>;
}

/** The parts of the shell's bridge Zentra uses. */
export interface Tauri {
    core: { invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
    event?: { listen<T>(name: string, handler: (e: { payload: T }) => void): Promise<() => void> };
    window?: { getCurrentWindow(): TauriWindow };
    webviewWindow?: {
        WebviewWindow: new (label: string, options: Record<string, unknown>) => { once(event: string, handler: () => void): Promise<unknown> };
    };
}

/** The bridge the desktop shell injects (`withGlobalTauri`); absent in a plain browser. */
export const tauri = (): Tauri | undefined => (globalThis as { __TAURI__?: Tauri }).__TAURI__;
