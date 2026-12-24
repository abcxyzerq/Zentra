# Connect MetaTrader 5

The `ZentraBridge` Expert Advisor in [`mt5/ZentraBridge.mq5`](../mt5/ZentraBridge.mq5) streams your terminal's symbols, price history, and live ticks to Zentra. It also executes the orders you confirm in Zentra's **Trade** panel, and never trades on its own.

Local apps on your computer can read data from the bridge, but only Zentra's own windows can place or modify trades: Zentra generates a secret in memory at startup, and the bridge rejects orders from any connection without it.

1. In MetaTrader 5, open **File > Open Data Folder** and copy both `ZentraBridge.mq5` and `ZentraTickSync.mq5` into `MQL5/Experts/`. Open `ZentraBridge.mq5` in MetaEditor and compile it (this compiles `ZentraTickSync` too). `ZentraTickSync` downloads ticks in the background for 15- and 30-second charts so the main bridge stays responsive.
2. Open **Tools > Options > Expert Advisors**, check **Allow WebRequest for listed URL**, and add `127.0.0.1`. Without this, MetaTrader 5 blocks the connection (error 4014 in the **Experts** log).
3. Drag **ZentraBridge** from the Navigator onto any chart and click **OK**. If you want to place trades from Zentra, also check **Allow Algo Trading** on the Expert Advisor's **Common** tab and turn on **Algo Trading** in the terminal's toolbar.
4. Start Zentra. The chart's top-left corner will show `Zentra Bridge … connected`, and Zentra will show **Connected to MetaTrader 5**.

It doesn't matter which symbol or timeframe you attach the Expert Advisor to; one instance serves every symbol your broker offers. Leave it attached and it will reconnect automatically whenever Zentra starts.

### Bridge options

| Input | Default | What it does |
| --- | --- | --- |
| Zentra port | `18765` | Change this together with `ZENTRA_MT5_TERMINAL_PORT` if port 18765 is already in use. |
| Server time conversion | Auto | Detects your broker's UTC offset, including US daylight saving. Switch to **Fixed** if detection is off for your broker. |
| Max bars per history request | `50000` | Caps how many bars are sent per request. Your terminal's **Max bars in chart** setting also applies. |
| Magic number of Zentra orders | `7701` | Tags orders placed by Zentra so other Expert Advisors can tell them apart. |
| Max slippage for market orders | `20` | Maximum allowed slippage in points when filling a market order. |

Charts connect to the bridge at `ws://127.0.0.1:18766`. Set `ZENTRA_MT5_CHART_PORT` to move it. Both ports accept local connections only.

### How bar times work

Intraday bars are converted from your broker's server time to UTC. Daily, weekly, and monthly bars keep your broker's calendar date so sessions that open the evening before in UTC still show under the right day.

## Troubleshooting

- **Order button is disabled with "Algo Trading is off".** Turn on **Algo Trading** in MetaTrader 5's toolbar, and check **Allow Algo Trading** in the ZentraBridge properties (`F7` on its chart).
- **An order is rejected.** The message shown is your broker's own reason (such as an invalid stop distance or a closed market).
- **The chart keeps loading.** Check the **Experts** tab in MetaTrader 5's Toolbox. Error `4014` means `127.0.0.1` is missing from **Tools > Options > Expert Advisors > Allow WebRequest for listed URL**.
- **First load of a weekly or monthly chart is slow.** MetaTrader 5 builds those bars from minute data the first time they are requested; subsequent loads are fast.
- **Missing bars after a disconnect.** Live updates resume once the terminal reconnects. Switch timeframes or reload the chart to fill any gap that formed while disconnected.
