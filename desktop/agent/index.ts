import { registerSettingsSection } from '../../src/plugin';
import { createBacktestRunner } from '../algo/backtest-runner';
import type { SpecLookup } from '../indicators/script/engine';
import { createScriptRunner } from '../indicators/script/engine';
import { readJson, writeJson } from '../lib/storage';
import { tauri } from '../lib/tauri';
import type { ScriptStore } from '../shell/script-store';
import type { Tabs } from '../shell/tabs';
import { installAgentBridge } from './bridge';
import { createAgentChip } from './chip';
import { createAgentLog } from './log';
import { perfTools } from './perf';
import { createBacktestTools } from './tools-backtest';
import { readTools } from './tools-read';
import { scriptTools } from './tools-scripts';
import { uiTools } from './tools-ui';
import type { AgentTool, ToolEnv } from './types';

/** Every tool an agent may call. None trades; keep it that way (test/desktop-agent-tools.test.ts pins the list). */
export const AGENT_TOOLS: readonly AgentTool[] = [...readTools, ...uiTools, ...scriptTools, ...createBacktestTools(createScriptRunner(), createBacktestRunner()), ...perfTools];

const ENABLED_KEY = 'zentra.agents.enabled';

export interface InstallAgentsOptions {
    tabs: () => Tabs | undefined;
    scripts: ScriptStore;
    specOf?: SpecLookup;
    titlebar: HTMLElement;
    mt5Status?: () => unknown;
    toast?: (message: string, kind: 'error' | 'info') => void;
}

/** The Allow agents setting, and while it is on the MCP bridge, the log buffer and the titlebar chip. */
export function installAgents(opts: InstallAgentsOptions): void {
    const t = tauri();
    if (!t) return;
    const { invoke } = t.core;
    const chip = createAgentChip(opts.titlebar, invoke, (e) => opts.toast?.(`Agents: ${e instanceof Error ? e.message : String(e)}`, 'error'));
    const log = createAgentLog();
    const entries = () => opts.tabs()?.entries() ?? [];
    const env: ToolEnv = {
        tabs: entries,
        front: () => entries().find((e) => e.workspace === opts.tabs()?.active()),
        selectTab: (id) => opts.tabs()?.select(id) ?? false,
        scripts: opts.scripts,
        log,
        specOf: opts.specOf,
        mt5Status: opts.mt5Status,
        cpuMs: () => invoke<number | null>('agent_cpu_sample').catch(() => null),
        recordCall: chip.recordCall,
    };

    let enabled = false;
    let stop: (() => void) | undefined;
    const apply = async (on: boolean): Promise<void> => {
        if (on === enabled) return;
        if (on) {
            const port = await invoke<number>('agent_enable', { on: true });
            stop = installAgentBridge(AGENT_TOOLS, env);
            const stopLog = log.start();
            const unbridge = stop;
            stop = () => (unbridge(), stopLog());
            chip.setEnabled(true, port);
        } else {
            stop?.();
            stop = undefined;
            // The bridge is gone whatever the shell answers, so the state says so first.
            enabled = false;
            chip.setEnabled(false);
            await invoke('agent_enable', { on: false });
        }
        enabled = on;
    };
    // One change at a time: each runs after the last settled, so the last request decides the state.
    let chain: Promise<void> = Promise.resolve();
    const set = (on: boolean): void => {
        chain = chain.then(() =>
            apply(on).then(
                () => writeJson(ENABLED_KEY, on),
                (e) => {
                    writeJson(ENABLED_KEY, enabled);
                    opts.toast?.(`Agents: ${e instanceof Error ? e.message : String(e)}`, 'error');
                },
            ),
        );
    };

    registerSettingsSection({
        id: 'desktop.agents',
        title: 'Agents',
        placement: 'advanced',
        rows: () => [{ kind: 'toggle', label: 'Allow agents', id: 'enabled', get: () => enabled, set }],
    });
    if (readJson(ENABLED_KEY) === true) set(true);
}
