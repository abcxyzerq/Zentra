// A Telegram bot as a notification channel. Every call is a form-encoded or multipart POST: a
// "simple" request, so the browser sends no CORS preflight, which the Bot API answers with an error.

interface Reply<T> {
    ok: boolean;
    result?: T;
    description?: string;
}

async function call<T>(token: string, method: string, body: URLSearchParams | FormData = new URLSearchParams(), signal?: AbortSignal): Promise<T> {
    const res = await fetch(`https://api.telegram.org/bot${token}/${method}`, { method: 'POST', body, signal });
    const reply = (await res.json()) as Reply<T>;
    if (!reply.ok) throw new Error(reply.description ?? `Telegram ${res.status}`);
    return reply.result as T;
}

export interface TelegramMessage {
    chat: { id: number };
    /** Epoch seconds. */
    date: number;
    text?: string;
}

export interface TelegramUpdate {
    update_id: number;
    message?: TelegramMessage;
}

/** The chat that last wrote to the bot (the user's /start), or null when nobody has yet. */
export async function findTelegramChat(token: string): Promise<string | null> {
    const updates = await call<TelegramUpdate[]>(token, 'getUpdates');
    for (let i = updates.length - 1; i >= 0; i--) {
        const id = updates[i]?.message?.chat.id;
        if (id != null) return String(id);
    }
    return null;
}

/**
 * The updates from `offset` on, waiting up to `wait` seconds for one to arrive. Asking from an
 * offset tells Telegram every earlier update was handled, so it never sends them again.
 */
export function telegramUpdates(token: string, offset: number, wait: number, signal?: AbortSignal): Promise<TelegramUpdate[]> {
    return call(token, 'getUpdates', new URLSearchParams({ offset: String(offset), timeout: String(wait), allowed_updates: '["message"]' }), signal);
}

export async function sendTelegram(token: string, chat: string, text: string): Promise<void> {
    await call(token, 'sendMessage', new URLSearchParams({ chat_id: chat, text }));
}

export async function sendTelegramPhoto(token: string, chat: string, photo: Blob, caption: string): Promise<void> {
    const body = new FormData();
    body.append('chat_id', chat);
    body.append('caption', caption);
    body.append('photo', photo, 'chart.png');
    await call(token, 'sendPhoto', body);
}

/** The menu of commands Telegram shows beside the message field. */
export async function setTelegramCommands(token: string, commands: ReadonlyArray<{ command: string; description: string }>): Promise<void> {
    await call(token, 'setMyCommands', new URLSearchParams({ commands: JSON.stringify(commands) }));
}
