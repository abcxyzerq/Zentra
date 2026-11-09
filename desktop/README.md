# Vela Desktop

Vela Desktop uses the system webview and the Vela workspace to chart the market data of
your MetaTrader 5 terminal. Drawings and workspace settings are saved locally. Vela
includes built-in indicators; Pine scripts need a separately configured scripting engine.

Install Node.js 22 or later and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/),
including Rust and the native build tools for your system. Then run:

```sh
npm ci
npm run desktop
```

Build on the target operating system with `npm run desktop:package`. Installers are
written under `src-tauri/target/release/bundle/`. On Windows this needs Microsoft C++
Build Tools and WebView2; Linux needs WebKitGTK and the other Tauri system packages.
The repository LICENSE and NOTICE apply.

## Connect MetaTrader 5

The VelaBridge Expert Advisor in [`mt5/VelaBridge.mq5`](mt5/VelaBridge.mq5) sends the
terminal's symbols, history and live bars to Vela Desktop, and places, closes and cancels
the orders you confirm in Vela Desktop's **Trade** panel. It never trades on its own.

1. In MetaTrader 5, open **File > Open Data Folder** and copy `VelaBridge.mq5` into
   `MQL5/Experts/`. In the Navigator, right-click **Expert Advisors** and choose
   **Refresh**, or open the file in MetaEditor and compile it.
2. Open **Tools > Options > Expert Advisors**, select **Allow WebRequest for listed URL**,
   and add `127.0.0.1`. The terminal blocks the Expert Advisor's connection without it
   (error 4014 in the **Experts** log).
3. Drag **VelaBridge** from the Navigator onto any chart and click **OK**. Charts need
   nothing more. To trade from Vela Desktop, also select **Allow Algo Trading** on the
   Expert Advisor's **Common** tab and turn on **Algo Trading** in the terminal's toolbar.
4. Start Vela Desktop. The chart's top-left corner shows `Vela Bridge … connected`, and
   Vela Desktop shows **Connected to MetaTrader 5**.

The chart's symbol and timeframe do not matter: one attached Expert Advisor serves every
symbol your broker lists. Keep it attached, and the terminal reconnects it whenever Vela
Desktop starts.

### Options

| Input | Default | Use |
| --- | --- | --- |
| Vela Desktop port | `18765` | Change it together with `VELA_MT5_TERMINAL_PORT` when the port is taken. |
| Server time conversion | Auto | Detects the broker's offset from UTC, including brokers that follow US daylight saving. Choose **Fixed** for a broker the detection gets wrong. |
| Max bars per history request | `50000` | Caps one history request. The terminal's **Max bars in chart** setting also limits history. |
| Magic number of Vela orders | `7701` | Marks the orders Vela Desktop places, so other Expert Advisors can tell them apart. |
| Max slippage for market orders | `20` | The most a market order may fill away from the quoted price, in points. |

Charts connect to the bridge on `ws://127.0.0.1:18766`; set `VELA_MT5_CHART_PORT` to move
it, and pass the same URL to `new Mt5Provider({ url })`. Both ports accept local
connections only, and the chart port accepts pages served from this computer only.

### Time

Intraday bars are converted from the broker's server time to UTC. Daily, weekly and
monthly bars keep the broker's calendar date, so a session that opens on the previous
UTC evening is still labeled with its own date.

## Trade

Open the **Trade** panel from the button at the top right. It works on the active chart's
symbol; its header shows whether the account is demo or real, and the equity.

- **Order types.** Pick **Sell** or **Buy** on the price tiles, then **Market**, **Limit** or **Stop**. A
  limit waits for a better price and a stop for a breakout; the panel tells you when the
  price is on the wrong side of the market.
- **Stop loss and take profit** are prices, each behind a switch. The field shows its distance
  from the entry; **Est. loss**, **Est. profit** and **R:R** follow every change.
- **Size by** risk or volume. **Risk % of balance** and **Risk amount** size the order so
  that hitting the stop loses that much, using the terminal's tick value in your account
  currency; they need a stop loss. **Lots** sends a fixed volume and still shows its risk.
  Sizes round down to the symbol's volume step. The chips below the field set common values.
- **From a drawing.** Select a **Long Position** or **Short Position** drawing and the
  panel copies its entry, stop and target, and picks a limit or stop order by where the
  entry sits against the market.
- **Confirm.** Every order, close and cancel needs a second click on the same button
  within five seconds; a bar on the button shows the time left.

### On the chart

Open positions and pending orders show as price lines with a tag: solid for a position,
dashed for a pending order, dotted for a stop loss (orange) or take profit (green).

- Drag a pending order's tag to move its price. Its stop loss and take profit move with it.
- Drag a stop loss or take profit tag to move it. Drag the dashed **TP** or **SL** chip beside
  an entry to add a missing one. Press Esc while dragging to cancel.
- Click **×** on a tag, then click again within five seconds, to close the position, cancel the
  order, or remove the stop loss or take profit.

An open position's entry cannot move. A change the broker rejects snaps back, and the reason
appears as a message.

The panel reads the terminal once a second. The Trade panel trades on whichever account
the terminal is logged in to, demo or real, and shows which one at the top.

## Troubleshooting

- **The order button stays disabled with "Algo Trading is off".** Turn on **Algo Trading**
  in the terminal's toolbar, and select **Allow Algo Trading** in the Expert Advisor's
  properties (F7 on its chart).
- **An order is rejected.** The message is the terminal's own reason, such as an invalid
  stop or a closed market.

- **The chart keeps loading.** Check the **Experts** tab in the terminal's Toolbox. Error
  4014 means `127.0.0.1` is missing from the WebRequest list.
- **The first load of a long timeframe is slow.** The terminal builds weekly and monthly
  history from its minute data the first time they are asked for; later loads are fast.
- **Bars are missing after a disconnect.** Live updates resume when the terminal
  reconnects. Switch the timeframe or reload to fetch the bars that closed in between.
