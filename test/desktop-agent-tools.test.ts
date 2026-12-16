import { describe, expect, it } from 'vitest';
import { AGENT_TOOLS } from '../desktop/agent';

describe('agent tool allowlist', () => {
    it('is exactly the reviewed set', () => {
        expect(AGENT_TOOLS.map((t) => t.name).sort()).toEqual(
            'add_drawing add_indicator backtest backtest_sweep delete_preset delete_script get_bars get_logs get_state inspect_chart list_drawings list_indicator_types list_scripts maximize_cell perf_sample read_script remove_drawing remove_indicator run_script save_preset save_script screenshot set_active_cell set_active_tab set_layout set_symbol set_timeframe toggle_panel update_indicator'.split(' '),
        );
    });

    it('has no name that could trade or run free-form actions', () => {
        for (const { name } of AGENT_TOOLS) expect(name).not.toMatch(/order|trade|close|cancel|modify|live|flatten|eval|click/);
    });
});
