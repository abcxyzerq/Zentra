# Zentra

Zentra is a desktop charting and trading app for MetaTrader 5. You chart your broker's
symbols, trade from the chart and keep a journal of your trades, all in one window. It runs
on Windows and Linux as a [Tauri](https://tauri.app) app.

Zentra is a fork of [Vela™](https://velacharts.dev), the open-source charting library by
LuxAlgo.

## Features

- Charts in tabs, multi-chart layouts and pop-out windows, with drawing tools, bar replay
  and 70+ built-in indicators, including Killzones, HTF Candles, Macros, SMT, Session
  Levels, CISD, Opening Gaps and a session volume profile.
- Market, limit and stop orders sized by risk, from the Trade panel or from a position
  drawing. Positions and orders show as price lines you drag to change.
- Optional prop-firm limits: no trading around high-impact news, past a daily loss, without
  a stop loss or over a risk cap.
- Price alerts, fill sounds and a Telegram bot that reports fills and answers commands. The
  bot never trades.
- Zentra Journal: your closed trades with notes, ratings and pictures, an equity curve, a
  P&L calendar and reports.

## Get started

Install Node.js 22+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/),
then:

```sh
npm ci
npm run desktop           # run the app
npm run desktop:package   # build an installer into src-tauri/target/release/bundle/
```

To connect MetaTrader 5, copy `desktop/mt5/ZentraBridge.mq5` and
`desktop/mt5/ZentraTickSync.mq5` into the terminal's `MQL5/Experts/`, compile ZentraBridge,
allow WebRequest for `127.0.0.1` and attach it to any chart. The
[desktop guide](desktop/README.md) has the details and troubleshooting.

## Repository layout

| Path | Contents |
| --- | --- |
| `desktop/` | The Zentra app and its MT5 Expert Advisors |
| `src-tauri/` | The Tauri host: MT5 relay, journal storage, windows |
| `src/`, `packages/vela-ui/` | The Vela charting library and its UI kit |
| `docs/` | [Library documentation](docs/index.md) |

## Development

```sh
npm run desktop:web:dev   # the app in a browser, http://localhost:5191
npm run typecheck
npm run lint
npm test
npm run build
```

## License

Apache License 2.0 (see [LICENSE](LICENSE)). Zentra includes the Vela™ charting library by
LuxAlgo under the [NOTICE](NOTICE) file: every chart shows a small Vela™ mark linking to the
[project page](https://velacharts.dev), and redistributions must keep the NOTICE file and
that mark.

MetaTrader is a trademark of MetaQuotes Ltd. Zentra is not affiliated with MetaQuotes or
LuxAlgo.
