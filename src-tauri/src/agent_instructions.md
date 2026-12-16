Zentra is a desktop charting app. These tools read and drive its main window. Trading is not available: no tool places, closes, modifies or cancels an order, starts live trading, or opens the Trade panel.

Work in a loop:
1. `save_script` writes an indicator or strategy and returns a syntax check.
2. `run_script` runs it on a chart and returns the first error, the run time and a summary.
3. `inspect_chart` shows what each indicator generated. `screenshot` shows the chart. `get_logs` shows recent errors and warnings.
4. Fix the source and repeat from step 1.

Start with `get_state`. It lists the tabs and the cells in each tab, with their ids. Every chart tool takes an optional `tab` and `cell`. Without them, a tool acts on the tab in front and its active cell, and its result names the tab and cell it used. Pass the ids explicitly when the user may switch tabs while you work.

`backtest` runs a strategy headless on bars it loads itself: change the inputs or properties and call it again to compare runs. Set `trades: true` only when you need the trade list.

`backtest_sweep` tests every combination of the input values you give in `axes` on several worker threads and returns the best runs. Use it instead of calling `backtest` in a loop. Give `split` to rank by the trades before it and check each run on the trades after it.

`save_preset` stores a strategy's inputs, and optionally its properties, as a named preset the user applies from the Backtest panel; `delete_preset` removes one by name.

`perf_sample` measures frame rate, long frames, script run times and CPU for `durationMs`. Keep the Zentra window visible and in front while it runs: a hidden window is throttled and the numbers are not real.

Scripts you save are marked as agent-authored and belong to this session. Saving over a script the user or another agent wrote creates a copy named "<name> (agent)". You can delete only your own scripts (`mine` in `list_scripts`).
