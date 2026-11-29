import { VelaWorkspace } from '../src/workspace';
import { Mt5Provider } from '../src/data/providers/mt5';
import { PineWorkerEngine } from '@luxalgo/vela-pinets';
import mainPine from './indicators/main.pine?raw';
import { registerDesktopIndicators } from './indicators';
import { installDesktopLook, DESKTOP_THEME_ID } from './shell/theme';
import { hideChartMark, installCredit } from './shell/credit';
import { linkWindow } from './shell/window-sync';
import { GEOMETRY_KEY, handoffKey, type PopOutChart, type PopOutHandoff } from './shell/popout';
import { readJson, writeJson } from './lib/storage';

// One chart popped out of a tab: its own data connection, no trading.
const id = new URLSearchParams(location.search).get('id') ?? '';
const handoff = readJson(handoffKey(id)) as PopOutHandoff | null;
const stage = document.getElementById('workspace')!;

if (!handoff) {
    stage.textContent = 'This window lost its chart. Close it and pop the chart out again.';
} else {
    await installDesktopLook();
    hideChartMark();
    const mt5 = new Mt5Provider();
    const ws = new VelaWorkspace(stage, {
        layout: false,
        live: true,
        theme: DESKTOP_THEME_ID,
        animations: false,
        // Indicator labels read a quarter smaller than the sizes they ask for.
        indicatorTextSize: 75,
        watermark: false,
        persist: false,
        providers: { mt5: () => mt5 },
        engines: { pine: () => new PineWorkerEngine() },
        indicators: [{ name: 'indexlibraryy', script: mainPine, language: 'pine', enabled: false }],
    });
    const root = stage.querySelector<HTMLElement>(':scope > .vela-workspace');
    if (root) installCredit(root);
    registerDesktopIndicators((text) => ws.toast(text, 'info', 4000));
    ws.applyState({ version: 1, layout: '1', charts: [handoff.chart] });
    const channel = new BroadcastChannel(handoff.channel);
    linkWindow(ws, channel, 'popout');
    const title = (): void => {
        document.title = `${ws.active.symbol} · ${ws.active.timeframe}`;
    };
    title();
    ws.on('state:changed', () => {
        title();
        const chart = ws.getState().charts[0];
        if (chart) channel.postMessage({ kind: 'chart', id, chart } satisfies PopOutChart);
    });
    addEventListener('pagehide', () => {
        writeJson(GEOMETRY_KEY, { x: screenX, y: screenY, width: innerWidth, height: innerHeight });
    });
}
