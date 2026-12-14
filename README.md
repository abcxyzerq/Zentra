# Zentra

Zentra is a desktop charting and trading app for MetaTrader 5. You can chart your broker's symbols, place and manage trades from the chart, test strategies, and keep a trade journal in one window. It runs on Windows and Linux as a [Tauri](https://tauri.app) app.

Zentra is a fork of [Vela™](https://velacharts.dev), the open-source charting library by LuxAlgo.

## What you get

- **Charts and indicators.** Open multiple tabs, split layouts, or pop-out windows on extra monitors. Zentra includes drawing tools, bar replay, and 70+ built-in indicators such as Killzones, HTF Candles, Macros, SMT, Session Levels, CISD, Opening Gaps, and Session Volume Profile.
- **Custom scripts and backtesting.** Write your own indicators and trading strategies in JavaScript. Backtest strategies across custom date ranges, multiple symbols, and timeframes, run Monte Carlo simulations, or trade live through ZentraAlgo.
- **Chart trading.** Place market and pending orders sized by risk from the Trade panel, one-click buttons, or a position drawing. Drag position, stop-loss, and take-profit lines directly on the chart.
- **Account guards.** Set optional prop-firm limits to block orders around high-impact news, past a daily loss cap, without a stop loss, or over a risk limit.
- **Journal, alerts, and Telegram.** Zentra Journal tracks your closed trades with notes, ratings, screenshots, an equity curve, a P&L calendar, and reports. You also get price alerts, fill sounds, and a read-only Telegram bot for notifications and chart snapshots.
- **Local agent bridge.** Optionally turn on a local MCP server so a coding agent can read charts, write scripts, and run backtests. Agents cannot place or manage trades.

## Get started

Install Node.js 22+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), then run:

```sh
npm ci
npm run desktop           # run the app
npm run desktop:package   # build an installer into src-tauri/target/release/bundle/
```

To connect MetaTrader 5, copy `desktop/mt5/ZentraBridge.mq5` and `desktop/mt5/ZentraTickSync.mq5` into your terminal's `MQL5/Experts/` folder, compile `ZentraBridge.mq5`, allow WebRequest for `127.0.0.1`, and attach it to any chart. See the [desktop guide](desktop/README.md) for the full setup and troubleshooting steps.

## Repository layout

| Path | What's inside |
| --- | --- |
| `desktop/` | The Zentra app, docs, and MT5 Expert Advisors |
| `src-tauri/` | The Tauri host: MT5 relay, agent server, journal storage, windows |
| `src/`, `packages/vela-ui/` | The Vela charting library and its UI kit |
| `docs/` | [Vela library documentation](docs/index.md) |

## Development

```sh
npm run desktop:web:dev   # run the app in a browser at http://localhost:5191
npm run typecheck
npm run lint
npm test
npm run build
```

## License

Apache License 2.0 (see [LICENSE](LICENSE)). Zentra includes the Vela™ charting library by LuxAlgo under the [NOTICE](NOTICE) file: every chart shows a small Vela™ mark linking to the [project page](https://velacharts.dev), and any redistribution must keep the NOTICE file and that mark.

MetaTrader is a trademark of MetaQuotes Ltd. Zentra is not affiliated with MetaQuotes or LuxAlgo.
