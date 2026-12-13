import type { Vela } from '../../src/Vela';
import type { VelaWorkspace } from '../../src/workspace';
import type { JsonSchema, ToolEnv } from './types';

export const TARGET_PROPS: JsonSchema['properties'] = {
    tab: { type: 'string', description: 'Tab id from get_state. Defaults to the tab in front.' },
    cell: { type: 'string', description: 'Chart id within the tab. Defaults to the tab\'s active chart.' },
};

/** Finds the chart a call addresses. An explicit id keeps hitting the same chart when the user switches tabs. */
export function resolveTarget(env: ToolEnv, params: { tab?: unknown; cell?: unknown }): { tab: string; cell: string; workspace: VelaWorkspace; chart: Vela } {
    const tab = typeof params.tab === 'string' ? params.tab : env.front()?.id;
    const entry = env.tabs().find((t) => t.id === tab);
    if (!entry || tab === undefined) throw new Error(`no tab ${tab ?? ''}`.trim());
    const { workspace } = entry;
    const cellId = typeof params.cell === 'string' ? params.cell : workspace.active.id;
    const cell = workspace.cell(cellId);
    if (!cell) throw new Error(`no cell ${cellId} in tab ${tab}`);
    return { tab, cell: cellId, workspace, chart: cell.chart };
}
