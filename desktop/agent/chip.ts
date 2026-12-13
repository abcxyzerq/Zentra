import { injectStyles } from '../../src/ui';
import { attrs, el } from '../lib/dom';
import type { Tauri } from '../lib/tauri';

/** How long the chip stays lit after a call. */
export const LIT_MS = 10_000;
const RECENT = 20;

type Invoke = Tauri['core']['invoke'];

export interface AgentChip {
    /** Shows or hides the chip; `port` fills the connect command. */
    setEnabled(on: boolean, port?: number): void;
    recordCall(name: string): void;
}

const CSS = `
.vd-agent { position:relative; display:flex; align-items:center; margin:0 6px; }
.vd-agent[hidden] { display:none; }
.vd-agent-chip { all:unset; box-sizing:border-box; cursor:pointer; padding:4px 10px; border-radius:11px; font:12px/1 inherit; color:inherit; opacity:.55; border:1px solid currentColor; }
.vd-agent-chip:hover { opacity:.85; }
.vd-agent[data-lit] .vd-agent-chip { opacity:1; color:#3ddc97; }
.vd-agent-pop { position:absolute; top:calc(100% + 6px); right:0; z-index:1000; width:380px; padding:12px; border-radius:8px; background:#1e222d; color:#d1d4dc; border:1px solid rgba(255,255,255,.12); box-shadow:0 8px 24px rgba(0,0,0,.45); font:12px/1.4 inherit; -webkit-app-region:no-drag; }
.vd-agent-pop[hidden] { display:none; }
.vd-agent-pop code { display:block; margin:6px 0; padding:6px; border-radius:4px; background:rgba(0,0,0,.35); word-break:break-all; user-select:text; font:11px/1.4 monospace; }
.vd-agent-pop button { all:unset; cursor:pointer; margin-right:8px; padding:3px 8px; border-radius:4px; border:1px solid rgba(255,255,255,.2); }
.vd-agent-pop button:hover { background:rgba(255,255,255,.1); }
.vd-agent-pop ul { margin:8px 0 0; padding:0; list-style:none; max-height:180px; overflow:auto; }
.vd-agent-pop li { display:flex; justify-content:space-between; padding:1px 0; opacity:.8; }
`;

/** The titlebar's Agent chip: lit while a call ran in the last 10 s; a click opens the connect command, Reset token and the last calls. */
export function createAgentChip(titlebar: HTMLElement, invoke: Invoke, onError: (e: unknown) => void): AgentChip {
    injectStyles('vd-agent-chip', CSS);
    const root = el('div', 'vd-agent');
    root.hidden = true;
    const chip = attrs(el('button', 'vd-agent-chip', 'Agent'), { type: 'button', title: 'Agents connected to Zentra' });
    const pop = el('div', 'vd-agent-pop');
    pop.hidden = true;
    root.append(chip, pop);
    titlebar.insertBefore(root, titlebar.querySelector('.vd-win'));

    const calls: Array<{ name: string; at: number }> = [];
    let port = 18769;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const render = async (): Promise<void> => {
        const token = await invoke<string>('agent_token').catch(() => '');
        const command = `claude mcp add --transport http zentra http://127.0.0.1:${port}/mcp --header "Authorization: Bearer ${token}"`;
        const code = el('code', {}, command);
        const copy = attrs(el('button', {}, 'Copy'), { type: 'button' });
        copy.addEventListener('click', () => void navigator.clipboard?.writeText(command).catch(onError));
        const reset = attrs(el('button', {}, 'Reset token'), { type: 'button' });
        reset.addEventListener('click', () => {
            void invoke('agent_token_reset').then(render).catch(onError);
        });
        const list = el('ul');
        for (const c of calls.slice(-RECENT).reverse()) list.append(el('li', {}, el('span', {}, c.name), el('span', {}, new Date(c.at).toLocaleTimeString())));
        pop.replaceChildren(el('div', {}, 'Agents can read charts and edit scripts and indicators. They cannot trade.'), code, copy, reset, list);
    };
    chip.addEventListener('click', () => {
        pop.hidden = !pop.hidden;
        if (!pop.hidden) void render();
    });
    document.addEventListener('pointerdown', (e) => {
        if (!root.contains(e.target as Node)) pop.hidden = true;
    });

    return {
        setEnabled(on, p) {
            root.hidden = !on;
            if (!on) pop.hidden = true;
            if (p) port = p;
        },
        recordCall(name) {
            calls.push({ name, at: Date.now() });
            if (calls.length > RECENT) calls.shift();
            root.setAttribute('data-lit', '');
            clearTimeout(timer);
            timer = setTimeout(() => root.removeAttribute('data-lit'), LIT_MS);
            if (!pop.hidden) void render();
        },
    };
}
