import { tauri } from './tauri';

/** The secret that lets this window trade through the MT5 relays; null in a browser or when the shell refuses. */
export async function relayToken(): Promise<string | null> {
    try {
        return (await tauri()?.core.invoke<string>('relay_token')) ?? null;
    } catch {
        return null;
    }
}

/** A relay URL that carries the token, or the plain URL (read-only access) without one. */
export const relayUrl = (url: string, token: string | null): string => (token ? `${url}/?token=${encodeURIComponent(token)}` : url);
