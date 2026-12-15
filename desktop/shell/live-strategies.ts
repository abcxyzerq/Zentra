import type { AlgoRunner } from '../algo/runner';

// The live runner of this window. Only the main window has one: a pop-out runs no strategies,
// or every wish would be sent twice. Strategies trade from the Strategies canvas, never from a chart.

/** The Strategies tab: its id lives here so the script library can open it without importing the canvas. */
export const STRATEGY_PANEL_ID = 'desktop.strategies';

let runner: AlgoRunner | undefined;

export function setLiveRunner(next: AlgoRunner | undefined): void {
    runner = next;
}

export const liveRunner = (): AlgoRunner | undefined => runner;
