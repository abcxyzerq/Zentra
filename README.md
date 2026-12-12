# Zentra

Zentra is a desktop charting and trading app for MetaTrader 5. It draws your terminal's
market data in fast native charts, lets you place and manage orders from the chart, and
keeps a trade journal next to them. It runs on Windows and Linux as a
[Tauri](https://tauri.app) app on the system webview.

Zentra is built on [Vela™](https://velacharts.dev), the open-source charting library by
LuxAlgo. This repository is a fork of Vela: the library lives in `src/` and `packages/`,
and the desktop app in `desktop/` and `src-tauri/`.

## Features

- **MetaTrader 5 data.** One Expert Advisor, ZentraBridge, serves every symbol your broker
  lists: history, live bars, and 15- and 30-second timeframes built from ticks.
- **Charts.** Tabs, multi-chart layouts, presets, pop-out windows, light and dark themes,
  drawing tools, bar replay, and 70+ built-in indicators. Zentra adds Killzones, HTF
  Candles, Macros, SMT, a session volume profile, Session Levels, CISD and Opening Gaps.
  Every indicator is built in: Zentra does not run Pine scripts.
- **Trade panel.** Market, limit and stop orders with stop loss and take profit, sizing by
  risk percent, risk amount or lots, and orders copied from a Long or Short Position
  drawing. Every order needs a second click to confirm.
- **Trading on the chart.** Positions and orders show as price lines. Drag them to move
  prices, add a missing stop loss or take profit, move a stop to break even, or close with
  two clicks. Closed trades show as arrows and lines on the chart.
- **Account guards.** Optional prop-firm style limits block new orders around high-impact
  news, past a daily loss, without a stop loss, over a risk cap, or past a trade count.
  They never block closing a trade.
- **Alerts and notifications.** Price alerts, fill sounds, system notifications, and an
  optional Telegram bot that sends fills and answers `/summary`, `/stats`, `/trades`,
  `/calendar`, `/positions` and `/alerts` with journal cards, and `/chart` with a chart
  picture. The bot only reports; it never trades.
- **Journal.** Zentra Journal opens in the right sidebar: your closed trades from
  MetaTrader 5 with ratings, setups, mistakes, notes and pictures, their figures and
  equity curve, a calendar of daily P&L, reports by symbol, time and setup, a session plan,
  and the limits of a funded-account challenge.

## Get started

Install Node.js 22 or later and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), including Rust. Then run:

```sh
npm ci
npm run desktop
```

To build an installer on the target system, run `npm run desktop:package`. Installers are
written to `src-tauri/target/release/bundle/`.

Then connect MetaTrader 5: copy `desktop/mt5/ZentraBridge.mq5` and
`desktop/mt5/ZentraTickSync.mq5` into the terminal's `MQL5/Experts/`, compile
ZentraBridge, allow WebRequest for `127.0.0.1`, and attach the Expert Advisor to any chart.

The [desktop guide](desktop/README.md) covers each step, the bridge options, the Trade
panel, the journal, and troubleshooting.

## Repository layout

| Path | Contents |
| --- | --- |
| `desktop/` | The Zentra app: shell, trading, replay, indicators, and the MT5 Expert Advisors. |
| `src-tauri/` | The Tauri host: the MT5 relay, the journal's storage, and window management. |
| `src/` | The Vela charting library: core, renderer, workspace, and data providers. |
| `packages/vela-ui/` | The UI component kit. |
| `docs/` | Library documentation: [user guides](docs/index.md), architecture, and contributing. |
| `playground/` | A browser playground for the library. |

## Development

```sh
npm run desktop:web:dev   # the desktop UI in a browser, on http://localhost:5191
npm run playground        # the library playground, on http://localhost:5190
npm run typecheck
npm run lint
npm test
npm run build
```

## License and attribution

Zentra is licensed under the **Apache License, Version 2.0** (see [LICENSE](LICENSE)). It
includes the Vela™ charting library by LuxAlgo, and the [NOTICE](NOTICE) file applies to
it: every chart shows a small Vela™ attribution mark linking to the
[project page](https://velacharts.dev). Redistributions must keep the NOTICE file and that
attribution.

MetaTrader is a trademark of MetaQuotes Ltd. Zentra is not affiliated with MetaQuotes or
LuxAlgo.
