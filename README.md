# Zentra

Zentra is a native Windows charting and trading app for MetaTrader 5, written in Rust and rendered on the GPU. Chart your broker's symbols, trade straight from the chart, backtest strategies, and keep a trade journal in one window. The interface is available in English and Vietnamese.

[**Download the latest release**](https://github.com/abcxyzerq/Zentra/releases/latest) (Windows 10 or 11, 64-bit)

## Features

- Ten chart types, tabs, split layouts, and pop-out windows, with optional symbol, timeframe, crosshair, style, and drawing sync across charts.
- Over 70 built-in indicators (including SMT divergence and volume profiles) and drawing tools with reusable templates.
- Bar replay to step through historical candles and practice trades on a demo account.
- Chart trading with market and pending orders sized by risk or lots, draggable entry, stop-loss, and take-profit lines, and live readouts in money, R, or percent.
- Optional account guards to block orders near high-impact news, past a daily loss limit, without a stop loss, against an open trade, or over position and order-rate caps.
- JavaScript indicators and trading strategies with backtesting, side-by-side comparisons, parameter sweeps, simulations, and live execution through the `ZentraAlgo` Expert Advisor.
- Built-in trade journal fed by your closed account deals, complete with notes, a calendar, and reports.
- Price alerts, fill sounds, and Windows and Telegram notifications.
- Customizable keyboard and mouse side-button shortcuts for every command.
- Optional local MCP server so a coding agent can inspect charts, write scripts, and run backtests without trading access (see the [agent bridge guide](native/docs/agent-bridge.md)).

## Getting started

1. Grab `Zentra_X.Y.Z_x64-setup.exe` and the `.mq5` files from the [latest release](https://github.com/abcxyzerq/Zentra/releases/latest), then run the installer. It doesn't require administrator rights. Because the binary isn't code-signed yet, click **More info > Run anyway** if Windows SmartScreen prompts you.
2. In MetaTrader 5, open **File > Open Data Folder** and copy the `.mq5` files into `MQL5/Experts/`. Open `ZentraBridge.mq5` in MetaEditor and compile it.
3. Go to **Tools > Options > Expert Advisors**, enable **Allow WebRequest for listed URL**, and add `127.0.0.1`.
4. Drag **ZentraBridge** from the Navigator onto any chart (one chart covers every symbol). If you want to place trades from Zentra, also enable **Allow Algo Trading** on the Expert Advisor and turn on **Algo Trading** in the toolbar.

### Upgrading from 0.6.0 or earlier

The native app installs alongside the older version and offers to import your charts, drawings, settings, and journal on first launch without touching your old data. Close the older app before launching the new one so they don't fight over the same MetaTrader 5 ports.

## Building from source

You'll need [Rust](https://rustup.rs) with the MSVC toolchain. Run these commands inside `native/`:

```sh
cargo run --release -p zentra-app -- --demo   # sample data, no MetaTrader 5 needed
cargo run --release -p zentra-app -- --live   # connect to your MetaTrader 5 terminal
cargo test --workspace
```

## Repository layout

| Path | Contents |
| --- | --- |
| `native/` | The native Rust app |
| `reference/` | Sample data and layout fixtures for native tests |
| `desktop/mt5/` | MetaTrader 5 Expert Advisors |
| `desktop/docs/` | Guides for [indicator scripts](desktop/docs/indicator-scripts.md) and [algo trading](desktop/docs/algo-trading.md) |

## License

Apache License 2.0 (see [LICENSE](LICENSE)).

MetaTrader is a trademark of MetaQuotes Ltd. Zentra is not affiliated with MetaQuotes.
