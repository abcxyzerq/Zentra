import { registerWidgetAction } from '../src/plugin';
import type { WorkspaceWidgetContext } from '../src/workspace';

let closeReplay: (() => void) | null = null;
export function registerReplay(): void {
registerWidgetAction({
    id: 'desktop.replay', target: 'topbar', align: 'left', label: 'Replay', icon: 'replay',
    run: (context) => {
        if (closeReplay) { closeReplay(); return; }
        const ctx = context as WorkspaceWidgetContext;
        if (!ctx.replay.bounds) { ctx.toast('Replay requires loaded chart history.', 'error'); return; }
        const bar = document.createElement('div');
        bar.style.cssText = 'display:flex;align-items:center;gap:4px;padding:5px 8px;background:var(--vela-surface-overlay);color:var(--vela-fg);border:1px solid var(--vela-border);border-radius:6px;font:12px sans-serif;width:max-content;max-width:100%;';
        const btn = (label: string, title: string, run: () => void): HTMLButtonElement => {
            const b = document.createElement('button'); b.type = 'button'; b.textContent = label; b.title = title; b.setAttribute('aria-label', title);
            b.style.cssText = 'border:0;background:transparent;color:inherit;padding:5px 8px;cursor:pointer;border-radius:4px;'; b.onclick = run; return b;
        };
        let selecting = false;
        let subscriptions: Array<() => void> = [];
        const cancelSelection = (): void => { selecting = false; subscriptions.forEach((off) => off()); subscriptions = []; select.textContent = '⏮ Start bar'; };
        const select = btn('⏮ Start bar', 'Select start bar', () => {
            if (selecting) { cancelSelection(); return; }
            selecting = true; select.textContent = 'Select a bar…';
            subscriptions = ctx.cells.map((cell) => cell.chart.renderer.onClick((event) => {
                if (!selecting || event.time == null) return;
                cancelSelection();
                void ctx.replay.start({ from: event.time, cell: cell.id }).catch(() => ctx.toast('Could not start replay.', 'error'));
            }));
        });
        const play = btn('▶', 'Play or pause', () => { if (ctx.replay.state.playing) ctx.replay.pause(); else ctx.replay.play(Number(speed.value)); });
        const step = btn('⏭', 'Next bar', () => { ctx.replay.pause(); ctx.replay.step(); });
        const speed = document.createElement('select'); speed.setAttribute('aria-label', 'Replay speed');
        speed.style.cssText = 'background:transparent;color:inherit;border:0;padding:5px;';
        for (const [label, ms] of [['0.5x', '2000'], ['1x', '1000'], ['2x', '500'], ['5x', '200'], ['10x', '100']] as const) {
            const option = document.createElement('option'); option.textContent = label; option.value = ms; speed.append(option);
        }
        speed.value = '1000'; speed.onchange = () => { if (ctx.replay.state.playing) ctx.replay.play(Number(speed.value)); };
        const status = document.createElement('span'); status.style.cssText = 'padding:0 8px;white-space:nowrap;';
        const refresh = (): void => {
            const s = ctx.replay.state; play.textContent = s.playing ? '❚❚' : '▶';
            status.textContent = s.cursorTime == null ? 'Select a start bar' : `${new Date(s.cursorTime).toLocaleString()} · ${s.remaining} bars left`;
        };
        const offs = (['replay:start', 'replay:step', 'replay:play', 'replay:pause', 'replay:end'] as const).map((event) => ctx.replay.on(event, refresh));
        const close = btn('×', 'Close replay', () => closeReplay?.());
        const keydown = (event: KeyboardEvent): void => { if (event.key === 'Escape' && selecting) cancelSelection(); };
        document.addEventListener('keydown', keydown);
        bar.append(select, play, step, speed, status, close); refresh();
        const undock = ctx.dockStrip(bar);
        closeReplay = () => { cancelSelection(); offs.forEach((off) => off()); document.removeEventListener('keydown', keydown); ctx.replay.stop(); undock(); closeReplay = null; };
        select.click();
    },
});
}
