# Zentra

Zentra is a native Windows app for charting and trading with MetaTrader 5. It is written in Rust and draws on the GPU. You can chart your broker's symbols, place and manage trades from the chart, test strategies, and keep a trade journal in one window.

[**Download the latest release**](https://github.com/abcxyzerq/Zentra/releases/latest) (Windows 10 or 11, 64-bit)

## What you get

- **Charts.** Ten chart types, tabs, split layouts, and charts in their own windows. Charts in a layout can share their symbol, timeframe, crosshair, style, and drawings.
- **Indicators and drawings.** More than 70 built-in indicators, including SMT divergence and volume profiles, and a full set of drawing tools with templates.
- **Bar replay.** Step or play through past bars and practice trades on a simulated account.
- **Chart trading.** Market and pending orders sized by risk or by lots. Drag the entry, stop-loss, and take-profit lines, and read the result in money, R, or percent as you move them.
- **Account guards.** Optional limits that block an order near high-impact news, after a daily loss, without a stop loss, against an open trade, or past a number of positions or orders a minute.
- **Scripts and backtests.** Write indicators and strategies in JavaScript. Backtest them, compare them, sweep their inputs, and run simulations on the results. A strategy can also trade live through the ZentraAlgo Expert Advisor.
- **Journal.** Closed trades from your account with notes, a calendar, and reports.
- **Alerts.** Price alerts, fill sounds, and Windows and Telegram notifications.
- **Shortcuts.** Every command can be bound to keys or to a mouse side button.
- **Agent bridge.** An optional local MCP server that lets a coding agent read charts, write scripts, and run backtests. Agents cannot place or manage trades. See the [agent bridge guide](native/docs/agent-bridge.md).

The interface is in English and Vietnamese.

## Get started

1. Download `Zentra_X.Y.Z_x64-setup.exe` and the `.mq5` files from the [latest release](https://github.com/abcxyzerq/Zentra/releases/latest), then run the installer. It needs no administrator rights. It is not code-signed: on a SmartScreen warning, choose **More info > Run anyway**.
2. In MetaTrader 5, open **File > Open Data Folder** and copy the `.mq5` files into `MQL5/Experts/`. Open `ZentraBridge.mq5` in MetaEditor and compile it.
3. Open **Tools > Options > Expert Advisors**, check **Allow WebRequest for listed URL**, and add `127.0.0.1`.
4. Drag **ZentraBridge** from the Navigator onto any chart. One chart serves every symbol. To trade from Zentra, also check **Allow Algo Trading** for the Expert Advisor and turn on **Algo Trading** in the toolbar.

The [MetaTrader 5 guide](desktop/docs/metatrader-5.md) has the bridge's options and troubleshooting steps.

### Coming from 0.6.0 or earlier

The new Zentra installs beside the old one and offers to import its charts, drawings, settings, and journal at the first start. The old data is not changed. Close the old app first: both use the same MetaTrader 5 ports.

## Build from source

You need [Rust](https://rustup.rs) with the MSVC toolchain. Run the commands from `native/`:

```sh
cargo run --release -p zentra-app -- --demo   # made-up data, no MetaTrader 5
cargo run --release -p zentra-app -- --live   # your MetaTrader 5 terminal
cargo test --workspace
```

## Repository layout

| Path | What's inside |
| --- | --- |
| `native/` | The Zentra app, in Rust |
| `reference/` | Sample data and measured layouts for the native tests |
| `desktop/mt5/` | The MetaTrader 5 Expert Advisors |
| `desktop/docs/` | Guides to [indicator scripts](desktop/docs/indicator-scripts.md) and [algo trading](desktop/docs/algo-trading.md) |
| `desktop/indicators/` | Sources of the script runtime that the app embeds |

## License

Apache License 2.0 (see [LICENSE](LICENSE)).

MetaTrader is a trademark of MetaQuotes Ltd. Zentra is not affiliated with MetaQuotes.
