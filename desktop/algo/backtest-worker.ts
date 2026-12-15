// Dedicated Web Worker for the Backtest panel: runs strategies, simulations, and parameter sweeps
// off the UI thread so large ranges never freeze the interface or accumulate per-bar arrays on the main thread.
import { createBacktestWorkerHandler, WORKER_DUTY, type BacktestWorkerReply, type BacktestWorkerRequest } from './backtest-runner';

const handle = createBacktestWorkerHandler((msg: BacktestWorkerReply) => {
    self.postMessage(msg);
}, WORKER_DUTY);

self.onmessage = (event: MessageEvent<BacktestWorkerRequest>) => {
    void handle(event.data);
};
