import type { VelaWorkspace } from '../src/workspace';
import { buildDesktopWorkspace, installChartWindow } from './shell/workspace';
import { registerShortcutSettings, routeStrayKeys } from './shell/shortcuts';
import { linkWindow } from './shell/window-sync';
import { GEOMETRY_KEY, handoffKey, type PopOutChart, type PopOutHandoff } from './shell/popout';
import { readJson, writeJson } from './lib/storage';

// One chart popped out of a tab: every tool, panel and trading control a tab has, on its own
// bridge connection. Its starred tools, timeframes and symbols and its indicator templates stay
// in step with the tab it came from.
const id = new URLSearchParams(location.search).get('id') ?? '';
const handoff = readJson(handoffKey(id)) as PopOutHandoff | null;
const stage = document.getElementById('workspace')!;

if (!handoff || typeof handoff.state !== 'string') {
    stage.textContent = 'This window lost its chart. Close it and pop the chart out again.';
} else {
    let ws: VelaWorkspace | undefined;
    const toast: VelaWorkspace['toast'] = (...args) => ws?.toast(...args);
    const win = await installChartWindow({ toast, workspaces: () => (ws ? [ws] : []) });
    // The chart lives in this window only while it is open; closing it hands the chart back to the tab.
    let saved = handoff.state;
    const workspace = buildDesktopWorkspace(stage, win, {
        storage: { get: () => saved, set: (_key, value) => void (saved = value) },
        key: 'popout',
        focus: true,
        single: true,
    });
    ws = workspace;
    registerShortcutSettings(() => [workspace]);
    routeStrayKeys(() => workspace);
    const channel = new BroadcastChannel(handoff.channel);
    linkWindow(workspace, channel, 'popout');
    const title = (): void => {
        document.title = `${workspace.active.symbol} · ${workspace.active.timeframe}`;
    };
    title();
    workspace.on('state:changed', () => {
        title();
        const chart = workspace.getState().charts[0];
        if (chart) channel.postMessage({ kind: 'chart', id, chart } satisfies PopOutChart);
    });
    addEventListener('pagehide', () => {
        writeJson(GEOMETRY_KEY, { x: screenX, y: screenY, width: innerWidth, height: innerHeight });
    });
}
