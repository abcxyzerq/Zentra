# Zentra

Zentra uses the system webview to chart the market data of
your MetaTrader 5 terminal. Drawings and workspace settings are saved locally. Zentra
includes built-in indicators and does not run Pine scripts.

Install Node.js 22 or later and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/),
including Rust and the native build tools for your system. Then run:

```sh
npm ci
npm run desktop
```

Build on the target operating system with `npm run desktop:package`. It first builds
Zentra Journal and stages its server and Node runtime in `src-tauri/journal/`
(`npm run desktop:journal`; the journal's repository sits next to this one, or set
`ZENTRA_JOURNAL_DIR` to it). Installers are written under `src-tauri/target/release/bundle/`. On Windows this needs Microsoft C++
Build Tools and WebView2; Linux needs WebKitGTK and the other Tauri system packages.
The repository LICENSE and NOTICE apply.

## Journal

The **Journal** button in the right sidebar opens Zentra Journal over the charts; the
header's restore button docks it as a column instead. Zentra starts the journal the first
time you open it, on `127.0.0.1` only, keeps its data in Zentra's data folder under
`journal/`, and stops it when Zentra closes. The journal reads your MetaTrader 5 deals
through the same bridge as the charts. To try the panel in the browser preview
(`npm run desktop:web:dev`), run the journal yourself and set `VITE_JOURNAL_URL` to its
address in `desktop/.env.local`.

## Connect MetaTrader 5

The ZentraBridge Expert Advisor in [`mt5/ZentraBridge.mq5`](mt5/ZentraBridge.mq5) sends the
terminal's symbols, history and live bars to Zentra, and places, closes and cancels
the orders you confirm in Zentra's **Trade** panel. It never trades on its own. It also
reads the account's closed deals for local apps that ask Zentra for them, such as a trade
journal on this computer; those requests only read.

1. In MetaTrader 5, open **File > Open Data Folder** and copy `ZentraBridge.mq5` and
   `ZentraTickSync.mq5` together into `MQL5/Experts/`. Open `ZentraBridge.mq5` in
   MetaEditor and compile it: that builds `ZentraTickSync` into it too. The helper brings
   each symbol's ticks into the terminal in the background for the 15- and 30-second
   timeframes, so the Expert Advisor keeps serving other charts meanwhile.
2. Open **Tools > Options > Expert Advisors**, select **Allow WebRequest for listed URL**,
   and add `127.0.0.1`. The terminal blocks the Expert Advisor's connection without it
   (error 4014 in the **Experts** log).
3. Drag **ZentraBridge** from the Navigator onto any chart and click **OK**. Charts need
   nothing more. To trade from Zentra, also select **Allow Algo Trading** on the
   Expert Advisor's **Common** tab and turn on **Algo Trading** in the terminal's toolbar.
4. Start Zentra. The chart's top-left corner shows `Zentra Bridge … connected`, and
   Zentra shows **Connected to MetaTrader 5**.

The chart's symbol and timeframe do not matter: one attached Expert Advisor serves every
symbol your broker lists. Keep it attached, and the terminal reconnects it whenever Vela
Desktop starts.

### Options

| Input | Default | Use |
| --- | --- | --- |
| Zentra port | `18765` | Change it together with `ZENTRA_MT5_TERMINAL_PORT` when the port is taken. |
| Server time conversion | Auto | Detects the broker's offset from UTC, including brokers that follow US daylight saving. Choose **Fixed** for a broker the detection gets wrong. |
| Max bars per history request | `50000` | Caps one history request. The terminal's **Max bars in chart** setting also limits history. |
| Magic number of Zentra orders | `7701` | Marks the orders Zentra places, so other Expert Advisors can tell them apart. |
| Max slippage for market orders | `20` | The most a market order may fill away from the quoted price, in points. |

Charts connect to the bridge on `ws://127.0.0.1:18766`; set `ZENTRA_MT5_CHART_PORT` to move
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
- **Account guards** hold back new orders that would break a prop firm's rules: around
  high-impact news, past a daily loss you set (floating losses count, and an order whose stop
  would cross the limit is refused too), without a stop loss or over a risk cap, against an
  open trade on the same symbol, past a number of open trades, or past a number of orders a
  minute. Each guard has its own switch and limit, saved per account. They apply to the
  MetaTrader 5 account only and never block closing, cancelling or moving a stop. The day
  starts at 00:00 server time (17:00 New York); its starting balance is the higher of balance
  and equity at that moment when Zentra was running, and otherwise the balance before the
  day's closed deals. News comes from a public weekly economic calendar, fetched with the
  system's `curl` once an hour while the news guard is on.

### On the chart

Open positions and pending orders show as price lines with a tag: solid for a position,
dashed for a pending order, dotted for a stop loss (orange) or take profit (green).

- Drag a pending order's tag to move its price. Its stop loss and take profit move with it.
- Drag a stop loss or take profit tag to move it. Drag the dashed **TP** or **SL** chip beside
  an entry to add a missing one. Press Esc while dragging to cancel.
- Click **×** on a tag, then click again within five seconds, to close the position, cancel the
  order, or remove the stop loss or take profit.
- Click **BE** on a position's tag, then again, to move its stop loss to the entry, or a few
  ticks past it in the trade's favor; set how many under **Trading** in the chart settings.
- Right-click the chart and choose **Add alert at this price** to set a price alert there. Click
  **×** on its tag to remove it.

The account's closed trades of the last days show on each chart of their symbol: an arrow and
the lots and price at every fill, and a dashed line from entry to exit, green for a profit and
red for a loss. Zentra also sends a system notification for every fill and price alert. Both
can be turned off under **Trading** in the chart settings.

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

## Code layout

`app.ts` builds the main window and `popout-window.ts` a chart popped out of it; both only
wire the modules below together, and build their charts with `shell/workspace.ts`, so a
popped-out chart has every tool and trading control a tab has.

- `trading/` — the account feed and which account each tab trades on, the Trade panel and
  its ticket, the price lines of positions, orders and the ticket, one-click Buy and Sell,
  fill sounds, system notifications, price alerts, closed trades and the account guards.
- `replay/` — the bar replay strip, its demo account and session times.
- `shell/` — the window around the charts: tabs, theme, presets and layouts, shortcuts, the
  quick wheel (hold Alt over a chart), pop-out windows and the Journal panel.
- `lib/` — small helpers every module shares: element building, change listeners, stored
  settings, number formats and the bridge to the app shell.
- `indicators/` — the built-in Killzones, HTF Candles, Macros, SMT, Session Volume Profile, Session Levels, CISD and
  Opening Gaps; `mt5/` — the ZentraBridge Expert Advisor.
