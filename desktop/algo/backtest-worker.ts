// Dedicated Web Worker for the Backtest panel: runs strategies, simulations, and parameter sweeps
// off the UI thread so large ranges never freeze the interface or accumulate per-bar arrays on the main thread.
import { createBacktestWorkerHandler, type BacktestWorkerReply, type BacktestWorkerRequest } from './backtest-runner';

const handle = createBacktestWorkerHandler((msg: BacktestWorkerReply) => {
    self.postMessage(msg);
});

self.onmessage = (event: MessageEvent<BacktestWorkerRequest>) => {
    handle(event.data);
};
