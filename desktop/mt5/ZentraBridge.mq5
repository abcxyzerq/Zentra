//+------------------------------------------------------------------+
//| ZentraBridge.mq5                                                   |
//| Streams MetaTrader 5 market data to Zentra over a local    |
//| TCP connection, and places the orders Zentra asks for.     |
//|                                                                  |
//| Protocol: newline-delimited JSON (UTF-8). The EA is the TCP      |
//| client because MQL5 sockets cannot listen; Zentra runs the |
//| listener and relays requests from the chart.                     |
//+------------------------------------------------------------------+
#property copyright "Zentra contributors"
#property version   "1.16"
#property description "Streams symbols, history, live bars and closed deals to Zentra,"
#property description "and places, closes and cancels the orders you confirm there."

#include <Trade\Trade.mqh>
// Keep ZentraTickSync.mq5 next to this file: compiling this Expert Advisor builds it in.
#resource "ZentraTickSync.ex5"

enum ENUM_ZENTRA_TIME_MODE
  {
   ZENTRA_TIME_AUTO  = 0, // Auto-detect the server offset
   ZENTRA_TIME_FIXED = 1  // Use the fixed offset below
  };

input string              InpHost               = "127.0.0.1";    // Zentra host
input uint                InpPort               = 18765;          // Zentra port
// Named anew in 1.16: a chart keeps the inputs it was saved with, and with them the old 100 ms.
input uint                InpPollMs             = 20;             // Live polling interval (ms)
input ENUM_ZENTRA_TIME_MODE InpTimeMode           = ZENTRA_TIME_AUTO; // Server time conversion
input int                 InpFixedOffsetMinutes = 120;            // Fixed server offset from UTC (minutes)
input int                 InpMaxBars            = 50000;          // Max bars per history request
input uint                InpHistoryWaitMs      = 4000;           // Wait for history download (ms)
input ulong               InpMagic              = 7701;           // Magic number of Zentra orders
input uint                InpDeviationPoints    = 20;             // Max slippage for market orders (points)

#define ZENTRA_PROTOCOL       2
#define ZENTRA_RETRY_MS       3000
#define ZENTRA_PING_MS        5000
#define ZENTRA_DETECT_MS      60000
#define ZENTRA_DEFAULT_BARS   2000
#define ZENTRA_CHUNK_BYTES    32768
#define ZENTRA_SEND_STALLS    500
#define ZENTRA_BARS_PER_SEND  1000
#define ZENTRA_DEALS_PER_PAGE 2000
// The most ticks, in server-time ms, a seconds-timeframe request reads when it has no start.
#define ZENTRA_TICK_SPAN_MS   345600000
#define ZENTRA_TICK_SYNC      "::ZentraTickSync.ex5"
// How often the symbols on Zentra's charts are checked for this month's ticks, and how long
// one symbol's download holds the next one back.
#define ZENTRA_WARM_MS        5000
#define ZENTRA_WARM_STALL_MS  60000
// How often a ZentraTickSync helper still waiting for ticks is reloaded to check again.
#define ZENTRA_TICK_RECHECK_MS 3000

struct ZentraSub
  {
   string            symbol;
   string            tfKey;
   ENUM_TIMEFRAMES   tf;
   datetime          last;
   double            o, h, l, c;
   long              v;
   int               secs;    // A seconds timeframe built from ticks; 0 for a terminal timeframe.
   ulong             lastMsc; // The newest tick a seconds stream has folded in.
  };

// A ZentraTickSync helper still bringing in a symbol's ticks.
struct ZentraTickLoad
  {
   string            symbol;
   int               handle;
   ulong             started;
   ulong             loaded;
  };

int     g_socket     = INVALID_HANDLE;
uchar   g_rx[];
ulong   g_nextTry    = 0;
ulong   g_lastPing   = 0;
ulong   g_lastDetect = 0;
int     g_lastErr    = 0;
bool    g_nyClose    = false;
int     g_offset     = 0;
ZentraSub g_subs[];
ZentraTickLoad g_tickLoads[];
ulong   g_lastWarm   = 0;
CTrade  g_trade;
// The account the last hello described: a change is announced with a new hello.
string  g_helloAccount = "";

//+------------------------------------------------------------------+
//| Lifecycle                                                        |
//+------------------------------------------------------------------+
int OnInit()
  {
   DetectServerTime();
   g_trade.SetExpertMagicNumber(InpMagic);
   g_trade.SetDeviationInPoints(InpDeviationPoints);
   g_trade.LogLevel(LOG_LEVEL_ERRORS);
   if(!EventSetMillisecondTimer(MathMax(InpPollMs, 20)))
      return(INIT_FAILED);
   ShowStatus();
   return(INIT_SUCCEEDED);
  }

void OnDeinit(const int reason)
  {
   EventKillTimer();
   for(int i = 0; i < ArraySize(g_tickLoads); i++)
      IndicatorRelease(g_tickLoads[i].handle);
   ArrayFree(g_tickLoads);
   Disconnect("");
   Comment("");
  }

void OnTick() {}

void OnTimer()
  {
   if(g_socket == INVALID_HANDLE)
     {
      TryConnect();
      return;
     }
   PumpRead();
   if(g_socket == INVALID_HANDLE)
      return;
   // A login to another account keeps this connection open; tell Zentra so it reloads.
   if(AccountKey() != g_helloAccount)
     {
      DetectServerTime();
      SendHello();
     }
   for(int i = 0; i < ArraySize(g_subs); i++)
      PollSub(i);
   ulong now = GetTickCount64();
   if(now - g_lastPing >= ZENTRA_PING_MS)
     {
      g_lastPing = now;
      SendLine("{\"ev\":\"ping\"}");
     }
   if(now - g_lastDetect >= ZENTRA_DETECT_MS)
      DetectServerTime();
   if(now - g_lastWarm >= ZENTRA_WARM_MS)
     {
      g_lastWarm = now;
      WarmTicks();
     }
  }

//+------------------------------------------------------------------+
//| Connection                                                       |
//+------------------------------------------------------------------+
void TryConnect()
  {
   ulong now = GetTickCount64();
   if(now < g_nextTry)
      return;
   g_nextTry = now + ZENTRA_RETRY_MS;
   int s = SocketCreate();
   if(s == INVALID_HANDLE)
     {
      ReportError(GetLastError(), "SocketCreate");
      return;
     }
   ResetLastError();
   if(!SocketConnect(s, InpHost, InpPort, 1000))
     {
      int err = GetLastError();
      SocketClose(s);
      ReportError(err, "SocketConnect");
      return;
     }
   g_socket = s;
   g_lastErr = 0;
   ArrayFree(g_rx);
   // The relay re-sends every live subscription after the hello.
   ArrayFree(g_subs);
   DetectServerTime();
   SendHello();
   g_lastPing = GetTickCount64();
   PrintFormat("Zentra Bridge: connected to %s:%u", InpHost, InpPort);
   ShowStatus();
  }

void Disconnect(const string why)
  {
   if(g_socket != INVALID_HANDLE)
     {
      SocketClose(g_socket);
      g_socket = INVALID_HANDLE;
      if(why != "")
         PrintFormat("Zentra Bridge: disconnected (%s)", why);
     }
   ArrayFree(g_rx);
   ArrayFree(g_subs);
   g_nextTry = GetTickCount64() + ZENTRA_RETRY_MS;
   ShowStatus();
  }

void ReportError(const int err, const string where)
  {
   if(err == g_lastErr)
      return;
   g_lastErr = err;
   PrintFormat("Zentra Bridge: %s failed (error %d). Start Zentra, and add %s to "
               "Tools > Options > Expert Advisors > Allow WebRequest for listed URL.",
               where, err, InpHost);
   ShowStatus();
  }

void ShowStatus()
  {
   string state = g_socket != INVALID_HANDLE ? "connected" : "waiting for Zentra";
   Comment(StringFormat("Zentra Bridge %s:%u - %s - %d live stream(s)\nServer offset: UTC%+.1f%s",
                        InpHost, InpPort, state, ArraySize(g_subs), g_offset / 3600.0,
                        g_nyClose ? " (follows US daylight saving)" : ""));
  }

bool SendLine(const string text)
  {
   return(SendRaw(text + "\n"));
  }

// Large payloads fail in a single SocketSend call, so bytes go out in bounded
// chunks, retrying briefly while the socket's send buffer is full.
bool SendRaw(const string text)
  {
   if(g_socket == INVALID_HANDLE)
      return(false);
   uchar buf[];
   // StringToCharArray appends a terminating zero; it is not sent.
   int len = StringToCharArray(text, buf, 0, WHOLE_ARRAY, CP_UTF8) - 1;
   int sent = 0;
   int stalls = 0;
   uchar chunk[];
   while(sent < len)
     {
      int size = MathMin(ZENTRA_CHUNK_BYTES, len - sent);
      ArrayCopy(chunk, buf, 0, sent, size);
      int n = SocketSend(g_socket, chunk, size);
      if(n > 0)
        {
         sent += n;
         stalls = 0;
         continue;
        }
      if(!SocketIsConnected(g_socket) || ++stalls > ZENTRA_SEND_STALLS)
        {
         Disconnect("send failed");
         return(false);
        }
      Sleep(10);
     }
   return(true);
  }

void PumpRead()
  {
   while(g_socket != INVALID_HANDLE)
     {
      if(!SocketIsConnected(g_socket))
        {
         Disconnect("closed by Zentra");
         return;
        }
      uint avail = SocketIsReadable(g_socket);
      if(avail == 0)
         return;
      uchar chunk[];
      int n = SocketRead(g_socket, chunk, avail, 50);
      if(n <= 0)
        {
         Disconnect("read failed");
         return;
        }
      int old = ArraySize(g_rx);
      ArrayResize(g_rx, old + n);
      ArrayCopy(g_rx, chunk, old, 0, n);

      int size = ArraySize(g_rx);
      int start = 0;
      for(int i = 0; i < size; i++)
        {
         if(g_rx[i] != 10)
            continue;
         if(i > start)
           {
            string line = CharArrayToString(g_rx, start, i - start, CP_UTF8);
            HandleLine(line);
            // A handler may have dropped the connection (and the buffer with it).
            if(g_socket == INVALID_HANDLE)
               return;
           }
         start = i + 1;
        }
      if(start >= size)
         ArrayFree(g_rx);
      else
         if(start > 0)
           {
            uchar tail[];
            ArrayCopy(tail, g_rx, 0, start, size - start);
            ArrayFree(g_rx);
            ArrayCopy(g_rx, tail);
           }
     }
  }

//+------------------------------------------------------------------+
//| Request dispatch                                                 |
//+------------------------------------------------------------------+
void HandleLine(const string &line)
  {
   string op = JsonGetString(line, "op");
   long   id = (long)JsonGetNumber(line, "id", -1);
   if(op == "bars")
      OpBars(id, line);
   else
      if(op == "symbols")
         OpSymbols(id);
      else
         if(op == "info")
            OpInfo(id, line);
         else
            if(op == "subscribe")
               OpSubscribe(line);
            else
               if(op == "unsubscribe")
                  OpUnsubscribe(line);
               else
                  if(op == "ping")
                     SendLine("{\"ev\":\"pong\"}");
                  else
                     if(op == "snapshot")
                        OpSnapshot(id, line);
                     else
                        if(op == "order")
                           OpOrder(id, line);
                        else
                           if(op == "close")
                              OpClose(id, line);
                           else
                              if(op == "cancel")
                                 OpCancel(id, line);
                              else
                                 if(op == "modify")
                                    OpModify(id, line);
                                 else
                                    if(op == "deals")
                                       OpDeals(id, line);
                                    else
                     if(id >= 0)
                        SendError(id, "unknown-op", "Unknown operation: " + op);
  }

// The logged-in account, and whether the terminal has finished logging in to it.
string AccountKey()
  {
   return(IntegerToString(AccountInfoInteger(ACCOUNT_LOGIN)) + "@" + AccountInfoString(ACCOUNT_SERVER)
          + (TerminalInfoInteger(TERMINAL_CONNECTED) ? "" : "?"));
  }

void SendHello()
  {
   g_helloAccount = AccountKey();
   string s = "{\"ev\":\"hello\",\"protocol\":" + IntegerToString(ZENTRA_PROTOCOL)
              + ",\"login\":" + IntegerToString(AccountInfoInteger(ACCOUNT_LOGIN))
              + ",\"connected\":" + (TerminalInfoInteger(TERMINAL_CONNECTED) ? "true" : "false")
              + ",\"server\":\"" + JsonEscape(AccountInfoString(ACCOUNT_SERVER))
              + "\",\"company\":\"" + JsonEscape(AccountInfoString(ACCOUNT_COMPANY))
              + "\",\"build\":" + IntegerToString(TerminalInfoInteger(TERMINAL_BUILD))
              + ",\"offset\":" + IntegerToString(g_offset)
              + ",\"usDst\":" + (g_nyClose ? "true" : "false")
              + ",\"deals\":true,\"seconds\":true}";
   SendLine(s);
  }

void SendError(const long id, const string code, const string message)
  {
   SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":false,\"error\":\"" + JsonEscape(code)
            + "\",\"message\":\"" + JsonEscape(message) + "\"}");
  }

void OpSymbols(const long id)
  {
   int total = SymbolsTotal(false);
   string out = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":[";
   for(int i = 0; i < total; i++)
     {
      string sym = SymbolName(i, false);
      if(i > 0)
         StringAdd(out, ",");
      StringAdd(out, "{\"ticker\":\"" + JsonEscape(sym)
                + "\",\"description\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_DESCRIPTION))
                + "\",\"type\":\"" + SymbolType(sym)
                + "\",\"path\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_PATH)) + "\"}");
     }
   StringAdd(out, "]}");
   SendLine(out);
  }

void OpInfo(const long id, const string &line)
  {
   string sym = JsonGetString(line, "symbol");
   if(!SymbolSelect(sym, true))
     {
      SendError(id, "unknown-symbol", sym);
      return;
     }
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double tick = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   if(tick <= 0)
      tick = SymbolInfoDouble(sym, SYMBOL_POINT);
   string s = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{"
              + "\"ticker\":\"" + JsonEscape(sym)
              + "\",\"description\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_DESCRIPTION))
              + "\",\"type\":\"" + SymbolType(sym)
              + "\",\"path\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_PATH))
              + "\",\"digits\":" + IntegerToString(digits)
              + ",\"tickSize\":" + DoubleToString(tick, digits + 2)
              + ",\"spread\":" + DoubleToString(MathMax(0, SymbolInfoDouble(sym, SYMBOL_ASK) - SymbolInfoDouble(sym, SYMBOL_BID)), digits)
              + ",\"contractSize\":" + DoubleToString(SymbolInfoDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE), 2)
              + ",\"currencyBase\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_CURRENCY_BASE))
              + "\",\"currencyProfit\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_CURRENCY_PROFIT))
              + "\"}}";
   SendLine(s);
  }

void OpBars(const long id, const string &line)
  {
   string sym = JsonGetString(line, "symbol");
   string key = JsonGetString(line, "tf");
   ENUM_TIMEFRAMES tf = PERIOD_M1;
   int secs = ParseSeconds(key);
   if(secs == 0 && !ParseTimeframe(key, tf))
     {
      SendError(id, "unsupported-timeframe", key);
      return;
     }
   if(!SymbolSelect(sym, true))
     {
      SendError(id, "unknown-symbol", sym);
      return;
     }
   if(secs > 0)
     {
      OpSecondBars(id, line, sym, secs);
      return;
     }
   long fromMs = (long)JsonGetNumber(line, "from", 0);
   long toMs   = (long)JsonGetNumber(line, "to", 0);
   int  limit  = (int)JsonGetNumber(line, "limit", 0);
   if(limit > InpMaxBars)
      limit = InpMaxBars;
   datetime stop = toMs > 0 ? ToServer(toMs, tf) : TimeTradeServer() + 7 * 86400;

   int want = limit > 0 ? limit : ZENTRA_DEFAULT_BARS;
   MqlRates r[];
   int n = -1;
   ulong deadline = GetTickCount64() + InpHistoryWaitMs;
   while(true)
     {
      ResetLastError();
      if(fromMs > 0)
         n = CopyRates(sym, tf, ToServer(fromMs, tf), stop, r);
      else
         n = CopyRates(sym, tf, stop, want, r);
      // An unsynchronized series answers with whatever is local while the terminal
      // downloads the rest; wait for the download unless the answer is already full.
      if(n >= 0 && (fromMs <= 0 && n >= want))
         break;
      if(n >= 0 && (bool)SeriesInfoInteger(sym, tf, SERIES_SYNCHRONIZED))
         break;
      if(GetTickCount64() >= deadline)
         break;
      Sleep(100);
     }
   if(n < 0)
     {
      if((bool)SeriesInfoInteger(sym, tf, SERIES_SYNCHRONIZED))
         n = 0;
      else
        {
         SendError(id, "history-loading", "History is still downloading for " + sym);
         return;
        }
     }

   int first = 0, last = n;
   if(fromMs > 0 && limit > 0 && n > limit)
      last = limit;
   else
      if(n > InpMaxBars)
         first = n - InpMaxBars;

   SendBars(id, r, first, last, tf, (int)SymbolInfoInteger(sym, SYMBOL_DIGITS));
  }

// One JSON line, written in batches so no single string grows to megabytes.
void SendBars(const long id, const MqlRates &r[], const int first, const int last, const ENUM_TIMEFRAMES tf, const int digits)
  {
   string out = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":[";
   for(int i = first; i < last; i++)
     {
      if(i > first)
         StringAdd(out, ",");
      StringAdd(out, BarJson(r[i], tf, digits));
      if((i - first + 1) % ZENTRA_BARS_PER_SEND == 0)
        {
         if(!SendRaw(out))
            return;
         out = "";
        }
     }
   StringAdd(out, "]}\n");
   SendRaw(out);
  }

//+------------------------------------------------------------------+
//| Seconds timeframes, built from the terminal's ticks               |
//+------------------------------------------------------------------+
int ParseSeconds(const string key)
  {
   if(key == "15S") return(15);
   if(key == "30S") return(30);
   return(0);
  }

// A tick's price: the bid, as the terminal draws its own bars, else the last trade.
double TickPrice(const MqlTick &t)
  {
   return(t.bid > 0 ? t.bid : t.last);
  }

long TickVolume(const MqlTick &t)
  {
   return(t.volume > 0 ? (long)t.volume : 1);
  }

// Folds ticks into bars of `secs` seconds, stamped in server time like the terminal's own.
int TicksToBars(const MqlTick &ticks[], const int n, const int secs, MqlRates &bars[])
  {
   int m = 0;
   ArrayResize(bars, 0, n / 8 + 16);
   for(int i = 0; i < n; i++)
     {
      double p = TickPrice(ticks[i]);
      if(p <= 0)
         continue;
      datetime t = (datetime)((long)(ticks[i].time_msc / 1000) / secs * secs);
      if(m == 0 || bars[m - 1].time != t)
        {
         ArrayResize(bars, m + 1, n / 8 + 16);
         bars[m].time = t;
         bars[m].open = p;
         bars[m].high = p;
         bars[m].low = p;
         bars[m].close = p;
         bars[m].tick_volume = TickVolume(ticks[i]);
         bars[m].real_volume = 0;
         bars[m].spread = 0;
         m++;
        }
      else
        {
         if(p > bars[m - 1].high)
            bars[m - 1].high = p;
         if(p < bars[m - 1].low)
            bars[m - 1].low = p;
         bars[m - 1].close = p;
         bars[m - 1].tick_volume += TickVolume(ticks[i]);
        }
     }
   return(m);
  }

// Ticks from `from` to `to` (server-time ms). While the terminal is still syncing them a first
// answer can be partial: wait for a clean one, up to the history wait.
int CopyTicksWait(const string sym, MqlTick &ticks[], const ulong from, const ulong to)
  {
   ulong deadline = GetTickCount64() + InpHistoryWaitMs;
   while(true)
     {
      ResetLastError();
      int n = CopyTicksRange(sym, ticks, COPY_TICKS_ALL, from, to);
      if(n >= 0 && GetLastError() == 0)
         return(n);
      if(GetTickCount64() >= deadline)
         return(n);
      Sleep(100);
     }
  }

// The first moment of the current month in server time, in ms. The terminal keeps ticks in
// one file per month and downloads a whole month the first time any of it is asked for.
// Seconds timeframes stop here, so they only ever need the month ZentraTickSync brings in.
ulong MonthStartMs()
  {
   MqlDateTime d;
   TimeToStruct(TimeTradeServer(), d);
   d.day = 1;
   d.hour = 0;
   d.min = 0;
   d.sec = 0;
   return((ulong)StructToTime(d) * 1000);
  }

void OpSecondBars(const long id, const string &line, const string sym, const int secs)
  {
   long fromMs = (long)JsonGetNumber(line, "from", 0);
   long toMs   = (long)JsonGetNumber(line, "to", 0);
   int  limit  = (int)JsonGetNumber(line, "limit", 0);
   int  want   = limit > 0 ? limit : ZENTRA_DEFAULT_BARS;
   if(want > InpMaxBars)
      want = InpMaxBars;
   ulong stop  = toMs > 0 ? (ulong)ToServer(toMs, PERIOD_M1) * 1000 + 999 : (ulong)(TimeTradeServer() + 60) * 1000;
   ulong floor = MonthStartMs();
   MqlTick ticks[];
   MqlRates bars[];
   int m = 0;
   if(stop < floor)
     {
      SendBars(id, bars, 0, 0, PERIOD_M1, 0);
      return;
     }
   if(!TicksReady(sym, true))
     {
      SendError(id, "history-loading", "Ticks are still downloading for " + sym);
      return;
     }
   if(fromMs > 0)
     {
      ulong from = (ulong)ToServer(fromMs, PERIOD_M1) * 1000;
      if(from < floor)
         from = floor;
      int n = CopyTicksWait(sym, ticks, from, stop);
      if(n < 0)
        {
         SendError(id, "history-loading", "Ticks are still downloading for " + sym);
         return;
        }
      m = TicksToBars(ticks, n, secs, bars);
     }
   else
     {
      // Without a start, read back from `stop` in pieces, each ending where the last began,
      // until `want` bars are in, across market pauses such as a weekend, up to
      // ZENTRA_TICK_SPAN_MS of ticks. Each tick is read once, and each piece starts on a bar's
      // open so no bar spans two pieces. The next piece is sized from the bars per ms so far.
      ulong barMs = (ulong)secs * 1000;
      ulong to = stop + 1;
      ulong read = 0;
      ulong step = (ulong)want * barMs;
      MqlRates piece[], joined[];
      while(m < want && to > floor && read < ZENTRA_TICK_SPAN_MS)
        {
         if(step > ZENTRA_TICK_SPAN_MS - read)
            step = ZENTRA_TICK_SPAN_MS - read;
         ulong from = to > step ? (to - step) / barMs * barMs : 0;
         if(from < floor)
            from = floor;
         int n = CopyTicksWait(sym, ticks, from, to - 1);
         if(n < 0)
           {
            SendError(id, "history-loading", "Ticks are still downloading for " + sym);
            return;
           }
         int k = TicksToBars(ticks, n, secs, piece);
         if(k > 0)
           {
            ArrayResize(joined, k + m);
            ArrayCopy(joined, piece, 0, 0, k);
            if(m > 0)
               ArrayCopy(joined, bars, k, 0, m);
            ArraySwap(bars, joined);
            m += k;
           }
         read += to - from;
         to = from;
         ulong need = (ulong)(want - m) * barMs;
         step = m > 0 ? (ulong)((double)(want - m) * read / m * 1.25) : read * 4;
         if(step < need)
            step = need;
        }
     }
   int first = 0, last = m;
   if(fromMs > 0 && limit > 0 && m > limit)
      last = limit;
   else
      if(m > want)
         first = m - want;
   SendBars(id, bars, first, last, PERIOD_M1, (int)SymbolInfoInteger(sym, SYMBOL_DIGITS));
  }

void PollSecondSub(const int i)
  {
   int secs = g_subs[i].secs;
   if(!TicksReady(g_subs[i].symbol, true))
      return;
   // The first poll starts at the forming bar's open.
   ulong from = g_subs[i].lastMsc > 0 ? g_subs[i].lastMsc + 1 : (ulong)((long)TimeTradeServer() / secs * secs) * 1000;
   MqlTick t[];
   int n = CopyTicksRange(g_subs[i].symbol, t, COPY_TICKS_ALL, from, (ulong)(TimeTradeServer() + 60) * 1000);
   if(n <= 0)
      return;
   for(int k = 0; k < n; k++)
     {
      double p = TickPrice(t[k]);
      if(p <= 0)
         continue;
      datetime bt = (datetime)((long)(t[k].time_msc / 1000) / secs * secs);
      if(bt != g_subs[i].last)
        {
         // Finish the bar that just closed before opening the next one.
         if(g_subs[i].last != 0)
            SendSubBar(i);
         g_subs[i].last = bt;
         g_subs[i].o = p;
         g_subs[i].h = p;
         g_subs[i].l = p;
         g_subs[i].c = p;
         g_subs[i].v = TickVolume(t[k]);
        }
      else
        {
         g_subs[i].h = MathMax(g_subs[i].h, p);
         g_subs[i].l = MathMin(g_subs[i].l, p);
         g_subs[i].c = p;
         g_subs[i].v += TickVolume(t[k]);
        }
     }
   g_subs[i].lastMsc = t[n - 1].time_msc;
   if(g_subs[i].last != 0)
      SendSubBar(i);
  }

// Whether this month's ticks of `sym` are in the terminal, so CopyTicks answers at once.
// If not and `start` is set, a ZentraTickSync helper brings them in without holding the EA.
bool TicksReady(const string sym, const bool start)
  {
   int k = FindTickLoad(sym);
   string flag = "ZentraTicks." + sym;
   if(GlobalVariableCheck(flag) && (ulong)GlobalVariableGet(flag) == MonthStartMs() / 1000)
     {
      if(k >= 0)
        {
         IndicatorRelease(g_tickLoads[k].handle);
         ArrayRemove(g_tickLoads, k, 1);
        }
      return(true);
     }
   ulong now = GetTickCount64();
   if(k >= 0 && now - g_tickLoads[k].loaded >= ZENTRA_TICK_RECHECK_MS)
     {
      // A fresh copy checks again once it loads: the helper has no timer of its own.
      IndicatorRelease(g_tickLoads[k].handle);
      g_tickLoads[k].handle = iCustom(sym, PERIOD_M1, ZENTRA_TICK_SYNC);
      g_tickLoads[k].loaded = now;
      if(g_tickLoads[k].handle == INVALID_HANDLE)
        {
         ReportError(GetLastError(), "iCustom(ZentraTickSync)");
         ArrayRemove(g_tickLoads, k, 1);
        }
     }
   if(k < 0 && start)
     {
      int h = iCustom(sym, PERIOD_M1, ZENTRA_TICK_SYNC);
      if(h == INVALID_HANDLE)
         ReportError(GetLastError(), "iCustom(ZentraTickSync)");
      else
        {
         int n = ArraySize(g_tickLoads);
         ArrayResize(g_tickLoads, n + 1);
         g_tickLoads[n].symbol = sym;
         g_tickLoads[n].handle = h;
         g_tickLoads[n].started = now;
         g_tickLoads[n].loaded = now;
        }
     }
   return(false);
  }

int FindTickLoad(const string sym)
  {
   for(int i = 0; i < ArraySize(g_tickLoads); i++)
      if(g_tickLoads[i].symbol == sym)
         return(i);
   return(-1);
  }

// Brings in this month's ticks for the symbols on Zentra's charts before a seconds timeframe
// asks for them, one symbol at a time so the download leaves the chart's own requests room.
// A symbol still loading after ZENTRA_WARM_STALL_MS keeps loading but no longer holds the next.
void WarmTicks()
  {
   ulong now = GetTickCount64();
   for(int i = ArraySize(g_tickLoads) - 1; i >= 0; i--)
      if(!TicksReady(g_tickLoads[i].symbol, false) && now - g_tickLoads[i].started < ZENTRA_WARM_STALL_MS)
         return;
   for(int i = 0; i < ArraySize(g_subs); i++)
      if(FindTickLoad(g_subs[i].symbol) < 0 && !TicksReady(g_subs[i].symbol, true))
         return;
  }

void SendSubBar(const int i)
  {
   MqlRates bar;
   bar.time = g_subs[i].last;
   bar.open = g_subs[i].o;
   bar.high = g_subs[i].h;
   bar.low = g_subs[i].l;
   bar.close = g_subs[i].c;
   bar.tick_volume = g_subs[i].v;
   bar.real_volume = 0;
   bar.spread = 0;
   SendBar(i, bar);
  }

//+------------------------------------------------------------------+
//| Trading                                                          |
//+------------------------------------------------------------------+
string Num(const double v, const int digits)
  {
   return(DoubleToString(v, digits));
  }

bool TradingAllowed(string &why)
  {
   if(!TerminalInfoInteger(TERMINAL_TRADE_ALLOWED))
      why = "Algo Trading is off in the terminal";
   else
      if(!MQLInfoInteger(MQL_TRADE_ALLOWED))
         why = "Allow Algo Trading in the ZentraBridge Expert Advisor settings";
      else
         if(!AccountInfoInteger(ACCOUNT_TRADE_ALLOWED))
            why = "Trading is not allowed on this account";
         else
            if(!AccountInfoInteger(ACCOUNT_TRADE_EXPERT))
               why = "The broker does not allow Expert Advisors to trade on this account";
            else
               return(true);
   return(false);
  }

string AccountJson()
  {
   string mode = "real";
   ENUM_ACCOUNT_TRADE_MODE m = (ENUM_ACCOUNT_TRADE_MODE)AccountInfoInteger(ACCOUNT_TRADE_MODE);
   if(m == ACCOUNT_TRADE_MODE_DEMO)
      mode = "demo";
   else
      if(m == ACCOUNT_TRADE_MODE_CONTEST)
         mode = "contest";
   string why = "";
   bool allowed = TradingAllowed(why);
   return("{\"login\":" + IntegerToString(AccountInfoInteger(ACCOUNT_LOGIN))
          + ",\"server\":\"" + JsonEscape(AccountInfoString(ACCOUNT_SERVER))
          + "\",\"currency\":\"" + JsonEscape(AccountInfoString(ACCOUNT_CURRENCY))
          + "\",\"mode\":\"" + mode
          + "\",\"balance\":" + Num(AccountInfoDouble(ACCOUNT_BALANCE), 2)
          + ",\"equity\":" + Num(AccountInfoDouble(ACCOUNT_EQUITY), 2)
          + ",\"margin\":" + Num(AccountInfoDouble(ACCOUNT_MARGIN), 2)
          + ",\"freeMargin\":" + Num(AccountInfoDouble(ACCOUNT_MARGIN_FREE), 2)
          + ",\"profit\":" + Num(AccountInfoDouble(ACCOUNT_PROFIT), 2)
          + ",\"leverage\":" + IntegerToString(AccountInfoInteger(ACCOUNT_LEVERAGE))
          + ",\"tradeAllowed\":" + (allowed ? "true" : "false")
          + ",\"tradeBlocked\":\"" + JsonEscape(why) + "\"}");
  }

// Everything a ticket needs to size and price an order on one symbol.
string SpecJson(const string sym)
  {
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double point = SymbolInfoDouble(sym, SYMBOL_POINT);
   double tick = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   if(tick <= 0)
      tick = point;
   return("{\"symbol\":\"" + JsonEscape(sym)
          + "\",\"digits\":" + IntegerToString(digits)
          + ",\"tickSize\":" + Num(tick, digits + 2)
          + ",\"tickValueLoss\":" + Num(SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_VALUE_LOSS), 8)
          + ",\"tickValueProfit\":" + Num(SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_VALUE_PROFIT), 8)
          + ",\"volumeMin\":" + Num(SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN), 8)
          + ",\"volumeMax\":" + Num(SymbolInfoDouble(sym, SYMBOL_VOLUME_MAX), 8)
          + ",\"volumeStep\":" + Num(SymbolInfoDouble(sym, SYMBOL_VOLUME_STEP), 8)
          + ",\"stopsLevel\":" + Num(SymbolInfoInteger(sym, SYMBOL_TRADE_STOPS_LEVEL) * point, digits)
          + ",\"bid\":" + Num(SymbolInfoDouble(sym, SYMBOL_BID), digits)
          + ",\"ask\":" + Num(SymbolInfoDouble(sym, SYMBOL_ASK), digits)
          + ",\"currencyProfit\":\"" + JsonEscape(SymbolInfoString(sym, SYMBOL_CURRENCY_PROFIT)) + "\"}");
  }

long ServerTimeMs(const datetime server)
  {
   return(BarTimeMs(server, PERIOD_M1));
  }

string OrderTypeKey(const ENUM_ORDER_TYPE t)
  {
   switch(t)
     {
      case ORDER_TYPE_BUY:
         return("buy");
      case ORDER_TYPE_SELL:
         return("sell");
      case ORDER_TYPE_BUY_LIMIT:
         return("buy_limit");
      case ORDER_TYPE_SELL_LIMIT:
         return("sell_limit");
      case ORDER_TYPE_BUY_STOP:
         return("buy_stop");
      case ORDER_TYPE_SELL_STOP:
         return("sell_stop");
      case ORDER_TYPE_BUY_STOP_LIMIT:
         return("buy_stop_limit");
      case ORDER_TYPE_SELL_STOP_LIMIT:
         return("sell_stop_limit");
      default:
         return("other");
     }
  }

void OpSnapshot(const long id, const string &line)
  {
   string out = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"account\":" + AccountJson() + ",\"positions\":[";
   bool first = true;
   int n = PositionsTotal();
   for(int i = 0; i < n; i++)
     {
      ulong ticket = PositionGetTicket(i);
      if(ticket == 0)
         continue;
      string sym = PositionGetString(POSITION_SYMBOL);
      int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
      bool buy = PositionGetInteger(POSITION_TYPE) == POSITION_TYPE_BUY;
      if(!first)
         StringAdd(out, ",");
      first = false;
      StringAdd(out, "{\"ticket\":" + IntegerToString(ticket)
                + ",\"symbol\":\"" + JsonEscape(sym)
                + "\",\"digits\":" + IntegerToString(digits)
                + ",\"side\":\"" + (buy ? "buy" : "sell")
                + "\",\"volume\":" + Num(PositionGetDouble(POSITION_VOLUME), 8)
                + ",\"price\":" + Num(PositionGetDouble(POSITION_PRICE_OPEN), digits)
                + ",\"current\":" + Num(PositionGetDouble(POSITION_PRICE_CURRENT), digits)
                + ",\"sl\":" + Num(PositionGetDouble(POSITION_SL), digits)
                + ",\"tp\":" + Num(PositionGetDouble(POSITION_TP), digits)
                + ",\"profit\":" + Num(PositionGetDouble(POSITION_PROFIT), 2)
                + ",\"swap\":" + Num(PositionGetDouble(POSITION_SWAP), 2)
                + ",\"time\":" + IntegerToString(ServerTimeMs((datetime)PositionGetInteger(POSITION_TIME)))
                + ",\"magic\":" + IntegerToString(PositionGetInteger(POSITION_MAGIC))
                + ",\"comment\":\"" + JsonEscape(PositionGetString(POSITION_COMMENT)) + "\"}");
     }
   StringAdd(out, "],\"orders\":[");
   first = true;
   n = OrdersTotal();
   for(int i = 0; i < n; i++)
     {
      ulong ticket = OrderGetTicket(i);
      if(ticket == 0)
         continue;
      string sym = OrderGetString(ORDER_SYMBOL);
      int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
      if(!first)
         StringAdd(out, ",");
      first = false;
      StringAdd(out, "{\"ticket\":" + IntegerToString(ticket)
                + ",\"symbol\":\"" + JsonEscape(sym)
                + "\",\"digits\":" + IntegerToString(digits)
                + ",\"type\":\"" + OrderTypeKey((ENUM_ORDER_TYPE)OrderGetInteger(ORDER_TYPE))
                + "\",\"volume\":" + Num(OrderGetDouble(ORDER_VOLUME_CURRENT), 8)
                + ",\"price\":" + Num(OrderGetDouble(ORDER_PRICE_OPEN), digits)
                + ",\"sl\":" + Num(OrderGetDouble(ORDER_SL), digits)
                + ",\"tp\":" + Num(OrderGetDouble(ORDER_TP), digits)
                + ",\"time\":" + IntegerToString(ServerTimeMs((datetime)OrderGetInteger(ORDER_TIME_SETUP)))
                + ",\"magic\":" + IntegerToString(OrderGetInteger(ORDER_MAGIC))
                + ",\"comment\":\"" + JsonEscape(OrderGetString(ORDER_COMMENT)) + "\"}");
     }
   StringAdd(out, "]");
   string sym = JsonGetString(line, "symbol");
   if(sym != "" && SymbolSelect(sym, true))
      StringAdd(out, ",\"spec\":" + SpecJson(sym));
   StringAdd(out, "}}");
   SendLine(out);
  }

string DealTypeKey(const ENUM_DEAL_TYPE t)
  {
   switch(t)
     {
      case DEAL_TYPE_BUY:
         return("buy");
      case DEAL_TYPE_SELL:
         return("sell");
      case DEAL_TYPE_BALANCE:
         return("balance");
      case DEAL_TYPE_CREDIT:
         return("credit");
      case DEAL_TYPE_BONUS:
         return("bonus");
      case DEAL_TYPE_CORRECTION:
         return("correction");
      default:
         return("other");
     }
  }

string DealEntryKey(const ENUM_DEAL_ENTRY e)
  {
   switch(e)
     {
      case DEAL_ENTRY_IN:
         return("in");
      case DEAL_ENTRY_OUT:
         return("out");
      case DEAL_ENTRY_INOUT:
         return("inout");
      case DEAL_ENTRY_OUT_BY:
         return("out_by");
      default:
         return("other");
     }
  }

// The account's closed deals, oldest first, a page at a time: a long history would
// otherwise become one line of tens of megabytes. "total" counts the whole range.
void OpDeals(const long id, const string &line)
  {
   long fromMs = (long)JsonGetNumber(line, "from", 0);
   long toMs   = (long)JsonGetNumber(line, "to", 0);
   int  offset = (int)MathMax(0, JsonGetNumber(line, "offset", 0));
   int  limit  = (int)JsonGetNumber(line, "limit", ZENTRA_DEALS_PER_PAGE);
   if(limit <= 0 || limit > ZENTRA_DEALS_PER_PAGE)
      limit = ZENTRA_DEALS_PER_PAGE;
   datetime from = fromMs > 0 ? ToServer(fromMs, PERIOD_M1) : 0;
   datetime to   = toMs > 0 ? ToServer(toMs, PERIOD_M1) : TimeTradeServer() + 86400;
   if(!HistorySelect(from, to))
     {
      SendError(id, "history-unavailable", "The terminal could not load the trade history");
      return;
     }
   int total = HistoryDealsTotal();
   int last = MathMin(total, offset + limit);
   string out = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"total\":" + IntegerToString(total)
                + ",\"deals\":[";
   bool first = true;
   for(int i = offset; i < last; i++)
     {
      ulong ticket = HistoryDealGetTicket(i);
      if(ticket == 0)
         continue;
      string sym = HistoryDealGetString(ticket, DEAL_SYMBOL);
      int digits = sym != "" ? (int)SymbolInfoInteger(sym, SYMBOL_DIGITS) : 2;
      long msc = HistoryDealGetInteger(ticket, DEAL_TIME_MSC);
      // Deal times are server clock; convert like M1 bars so both line up on the chart.
      long utcMs = msc - (long)OffsetAt((datetime)(msc / 1000) - 7200) * 1000;
      if(!first)
         StringAdd(out, ",");
      first = false;
      StringAdd(out, "{\"ticket\":" + IntegerToString(ticket)
                + ",\"order\":" + IntegerToString(HistoryDealGetInteger(ticket, DEAL_ORDER))
                + ",\"position\":" + IntegerToString(HistoryDealGetInteger(ticket, DEAL_POSITION_ID))
                + ",\"time\":" + IntegerToString(utcMs)
                + ",\"type\":\"" + DealTypeKey((ENUM_DEAL_TYPE)HistoryDealGetInteger(ticket, DEAL_TYPE))
                + "\",\"entry\":\"" + DealEntryKey((ENUM_DEAL_ENTRY)HistoryDealGetInteger(ticket, DEAL_ENTRY))
                + "\",\"symbol\":\"" + JsonEscape(sym)
                + "\",\"volume\":" + Num(HistoryDealGetDouble(ticket, DEAL_VOLUME), 8)
                + ",\"price\":" + Num(HistoryDealGetDouble(ticket, DEAL_PRICE), digits)
                + ",\"sl\":" + Num(HistoryDealGetDouble(ticket, DEAL_SL), digits)
                + ",\"tp\":" + Num(HistoryDealGetDouble(ticket, DEAL_TP), digits)
                + ",\"commission\":" + Num(HistoryDealGetDouble(ticket, DEAL_COMMISSION), 2)
                + ",\"swap\":" + Num(HistoryDealGetDouble(ticket, DEAL_SWAP), 2)
                + ",\"fee\":" + Num(HistoryDealGetDouble(ticket, DEAL_FEE), 2)
                + ",\"profit\":" + Num(HistoryDealGetDouble(ticket, DEAL_PROFIT), 2)
                + ",\"contractSize\":" + Num(sym != "" ? SymbolInfoDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE) : 0, 2)
                + ",\"magic\":" + IntegerToString(HistoryDealGetInteger(ticket, DEAL_MAGIC))
                + ",\"comment\":\"" + JsonEscape(HistoryDealGetString(ticket, DEAL_COMMENT)) + "\"}");
      if((i - offset + 1) % ZENTRA_BARS_PER_SEND == 0)
        {
         if(!SendRaw(out))
            return;
         out = "";
        }
     }
   StringAdd(out, "]}}\n");
   SendRaw(out);
  }

double SnapTo(const double price, const double tick, const int digits)
  {
   if(price <= 0)
      return(0);
   return(NormalizeDouble(MathRound(price / tick) * tick, digits));
  }

bool TradeDone(const uint retcode)
  {
   return(retcode == TRADE_RETCODE_DONE || retcode == TRADE_RETCODE_DONE_PARTIAL || retcode == TRADE_RETCODE_PLACED
          || retcode == TRADE_RETCODE_NO_CHANGES);
  }

void SendTradeResult(const long id, const bool sent)
  {
   uint retcode = g_trade.ResultRetcode();
   if(!sent || !TradeDone(retcode))
     {
      SendError(id, "trade-rejected", g_trade.ResultRetcodeDescription() + " (" + IntegerToString(retcode) + ")");
      return;
     }
   SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"retcode\":" + IntegerToString(retcode)
            + ",\"order\":" + IntegerToString(g_trade.ResultOrder())
            + ",\"deal\":" + IntegerToString(g_trade.ResultDeal())
            + ",\"price\":" + Num(g_trade.ResultPrice(), 8)
            + ",\"volume\":" + Num(g_trade.ResultVolume(), 8) + "}}");
  }

bool CheckTrading(const long id)
  {
   string why = "";
   if(TradingAllowed(why))
      return(true);
   SendError(id, "trading-disabled", why);
   return(false);
  }

void OpOrder(const long id, const string &line)
  {
   if(!CheckTrading(id))
      return;
   string sym = JsonGetString(line, "symbol");
   string type = JsonGetString(line, "type");
   if(!SymbolSelect(sym, true))
     {
      SendError(id, "unknown-symbol", sym);
      return;
     }
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double tick = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   if(tick <= 0)
      tick = SymbolInfoDouble(sym, SYMBOL_POINT);
   double step = SymbolInfoDouble(sym, SYMBOL_VOLUME_STEP);
   double volume = JsonGetNumber(line, "volume", 0);
   volume = NormalizeDouble(MathFloor(volume / step + 1e-9) * step, 8);
   if(volume < SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN) || volume > SymbolInfoDouble(sym, SYMBOL_VOLUME_MAX))
     {
      SendError(id, "invalid-volume", "Volume " + DoubleToString(volume, 2) + " is outside the symbol limits");
      return;
     }
   double price = SnapTo(JsonGetNumber(line, "price", 0), tick, digits);
   double sl = SnapTo(JsonGetNumber(line, "sl", 0), tick, digits);
   double tp = SnapTo(JsonGetNumber(line, "tp", 0), tick, digits);
   string comment = JsonGetString(line, "comment");
   bool pending = type != "buy" && type != "sell";
   if(pending && price <= 0)
     {
      SendError(id, "invalid-price", "A pending order needs a price");
      return;
     }
   g_trade.SetTypeFillingBySymbol(sym);
   bool sent;
   if(type == "buy")
      sent = g_trade.Buy(volume, sym, 0, sl, tp, comment);
   else
      if(type == "sell")
         sent = g_trade.Sell(volume, sym, 0, sl, tp, comment);
      else
         if(type == "buy_limit")
            sent = g_trade.BuyLimit(volume, price, sym, sl, tp, ORDER_TIME_GTC, 0, comment);
         else
            if(type == "sell_limit")
               sent = g_trade.SellLimit(volume, price, sym, sl, tp, ORDER_TIME_GTC, 0, comment);
            else
               if(type == "buy_stop")
                  sent = g_trade.BuyStop(volume, price, sym, sl, tp, ORDER_TIME_GTC, 0, comment);
               else
                  if(type == "sell_stop")
                     sent = g_trade.SellStop(volume, price, sym, sl, tp, ORDER_TIME_GTC, 0, comment);
                  else
                    {
                     SendError(id, "invalid-type", "Unknown order type: " + type);
                     return;
                    }
   SendTradeResult(id, sent);
  }

void OpClose(const long id, const string &line)
  {
   if(!CheckTrading(id))
      return;
   ulong ticket = (ulong)JsonGetNumber(line, "ticket", 0);
   if(!PositionSelectByTicket(ticket))
     {
      SendError(id, "unknown-ticket", "No open position " + IntegerToString(ticket));
      return;
     }
   SendTradeResult(id, g_trade.PositionClose(ticket));
  }

// Moves a position's stop loss and take profit, or a pending order's price and stops.
// A stop or target of 0 removes it.
void OpModify(const long id, const string &line)
  {
   if(!CheckTrading(id))
      return;
   ulong ticket = (ulong)JsonGetNumber(line, "ticket", 0);
   bool position = PositionSelectByTicket(ticket);
   if(!position && !OrderSelect(ticket))
     {
      SendError(id, "unknown-ticket", "No position or pending order " + IntegerToString(ticket));
      return;
     }
   string sym = position ? PositionGetString(POSITION_SYMBOL) : OrderGetString(ORDER_SYMBOL);
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double tick = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   if(tick <= 0)
      tick = SymbolInfoDouble(sym, SYMBOL_POINT);
   double sl = SnapTo(JsonGetNumber(line, "sl", 0), tick, digits);
   double tp = SnapTo(JsonGetNumber(line, "tp", 0), tick, digits);
   if(position)
     {
      SendTradeResult(id, g_trade.PositionModify(ticket, sl, tp));
      return;
     }
   double price = SnapTo(JsonGetNumber(line, "price", 0), tick, digits);
   if(price <= 0)
      price = OrderGetDouble(ORDER_PRICE_OPEN);
   SendTradeResult(id, g_trade.OrderModify(ticket, price, sl, tp,
                                           (ENUM_ORDER_TYPE_TIME)OrderGetInteger(ORDER_TYPE_TIME),
                                           (datetime)OrderGetInteger(ORDER_TIME_EXPIRATION)));
  }

void OpCancel(const long id, const string &line)
  {
   if(!CheckTrading(id))
      return;
   ulong ticket = (ulong)JsonGetNumber(line, "ticket", 0);
   if(!OrderSelect(ticket))
     {
      SendError(id, "unknown-ticket", "No pending order " + IntegerToString(ticket));
      return;
     }
   SendTradeResult(id, g_trade.OrderDelete(ticket));
  }

//+------------------------------------------------------------------+
//| Live streams                                                     |
//+------------------------------------------------------------------+
int FindSub(const string sym, const string key)
  {
   for(int i = 0; i < ArraySize(g_subs); i++)
      if(g_subs[i].symbol == sym && g_subs[i].tfKey == key)
         return(i);
   return(-1);
  }

void OpSubscribe(const string &line)
  {
   string sym = JsonGetString(line, "symbol");
   string key = JsonGetString(line, "tf");
   ENUM_TIMEFRAMES tf = PERIOD_M1;
   int secs = ParseSeconds(key);
   if((secs == 0 && !ParseTimeframe(key, tf)) || FindSub(sym, key) >= 0 || !SymbolSelect(sym, true))
      return;
   int n = ArraySize(g_subs);
   ArrayResize(g_subs, n + 1);
   g_subs[n].symbol  = sym;
   g_subs[n].tfKey   = key;
   g_subs[n].tf      = tf;
   g_subs[n].last    = 0;
   g_subs[n].secs    = secs;
   g_subs[n].lastMsc = 0;
   PollSub(n);
   ShowStatus();
  }

void OpUnsubscribe(const string &line)
  {
   int i = FindSub(JsonGetString(line, "symbol"), JsonGetString(line, "tf"));
   if(i < 0)
      return;
   int n = ArraySize(g_subs);
   for(int j = i; j < n - 1; j++)
      g_subs[j] = g_subs[j + 1];
   ArrayResize(g_subs, n - 1);
   ShowStatus();
  }

void PollSub(const int i)
  {
   if(g_subs[i].secs > 0)
     {
      PollSecondSub(i);
      return;
     }
   MqlRates r[];
   int n = CopyRates(g_subs[i].symbol, g_subs[i].tf, 0, 2, r);
   if(n <= 0)
      return;
   MqlRates cur = r[n - 1];
   long vol = BarVolume(cur);
   if(cur.time != g_subs[i].last)
     {
      // Finish the bar that just closed before opening the next one.
      if(g_subs[i].last != 0 && n == 2 && r[0].time == g_subs[i].last)
         SendBar(i, r[0]);
     }
   else
      if(cur.open == g_subs[i].o && cur.high == g_subs[i].h && cur.low == g_subs[i].l
         && cur.close == g_subs[i].c && vol == g_subs[i].v)
         return;
   g_subs[i].last = cur.time;
   g_subs[i].o = cur.open;
   g_subs[i].h = cur.high;
   g_subs[i].l = cur.low;
   g_subs[i].c = cur.close;
   g_subs[i].v = vol;
   SendBar(i, cur);
  }

void SendBar(const int i, const MqlRates &bar)
  {
   int digits = (int)SymbolInfoInteger(g_subs[i].symbol, SYMBOL_DIGITS);
   SendLine("{\"ev\":\"bar\",\"symbol\":\"" + JsonEscape(g_subs[i].symbol) + "\",\"tf\":\""
            + g_subs[i].tfKey + "\",\"bar\":" + BarJson(bar, g_subs[i].tf, digits) + "}");
  }

//+------------------------------------------------------------------+
//| Bars and time                                                    |
//+------------------------------------------------------------------+
long BarVolume(const MqlRates &bar)
  {
   return(bar.real_volume > 0 ? bar.real_volume : bar.tick_volume);
  }

string BarJson(const MqlRates &bar, const ENUM_TIMEFRAMES tf, const int digits)
  {
   return("[" + IntegerToString(BarTimeMs(bar.time, tf)) + ","
          + DoubleToString(bar.open, digits) + "," + DoubleToString(bar.high, digits) + ","
          + DoubleToString(bar.low, digits) + "," + DoubleToString(bar.close, digits) + ","
          + IntegerToString(BarVolume(bar)) + "]");
  }

bool ParseTimeframe(const string key, ENUM_TIMEFRAMES &tf)
  {
   if(key == "1")   { tf = PERIOD_M1;  return(true); }
   if(key == "2")   { tf = PERIOD_M2;  return(true); }
   if(key == "3")   { tf = PERIOD_M3;  return(true); }
   if(key == "4")   { tf = PERIOD_M4;  return(true); }
   if(key == "5")   { tf = PERIOD_M5;  return(true); }
   if(key == "6")   { tf = PERIOD_M6;  return(true); }
   if(key == "10")  { tf = PERIOD_M10; return(true); }
   if(key == "12")  { tf = PERIOD_M12; return(true); }
   if(key == "15")  { tf = PERIOD_M15; return(true); }
   if(key == "20")  { tf = PERIOD_M20; return(true); }
   if(key == "30")  { tf = PERIOD_M30; return(true); }
   if(key == "60")  { tf = PERIOD_H1;  return(true); }
   if(key == "120") { tf = PERIOD_H2;  return(true); }
   if(key == "180") { tf = PERIOD_H3;  return(true); }
   if(key == "240") { tf = PERIOD_H4;  return(true); }
   if(key == "360") { tf = PERIOD_H6;  return(true); }
   if(key == "480") { tf = PERIOD_H8;  return(true); }
   if(key == "720") { tf = PERIOD_H12; return(true); }
   if(key == "D")   { tf = PERIOD_D1;  return(true); }
   if(key == "W")   { tf = PERIOD_W1;  return(true); }
   if(key == "M")   { tf = PERIOD_MN1; return(true); }
   return(false);
  }

bool IsDailyPlus(const ENUM_TIMEFRAMES tf)
  {
   return(tf == PERIOD_D1 || tf == PERIOD_W1 || tf == PERIOD_MN1);
  }

// Daily and longer bars keep their server calendar date (stamped at 00:00 UTC) so a
// broker session that opens on the previous UTC evening is still labeled by its date.
long BarTimeMs(const datetime server, const ENUM_TIMEFRAMES tf)
  {
   if(IsDailyPlus(tf))
      return((long)server * 1000);
   return(((long)server - OffsetAt(server - 7200)) * 1000);
  }

datetime ToServer(const long ms, const ENUM_TIMEFRAMES tf)
  {
   datetime utc = (datetime)(ms / 1000);
   if(IsDailyPlus(tf))
      return(utc);
   return(utc + OffsetAt(utc));
  }

int OffsetAt(const datetime utc)
  {
   if(!g_nyClose)
      return(g_offset);
   return(7200 + (UsDst(utc) ? 3600 : 0));
  }

// Most brokers run on "New York close" time: UTC+2, or UTC+3 while the US observes
// daylight saving. Detecting that pattern lets history across DST changes convert
// correctly; any other offset is applied as a constant.
void DetectServerTime()
  {
   g_lastDetect = GetTickCount64();
   if(InpTimeMode == ZENTRA_TIME_FIXED)
     {
      g_nyClose = false;
      g_offset = InpFixedOffsetMinutes * 60;
      return;
     }
   long diff = (long)TimeTradeServer() - (long)TimeGMT();
   int now = (int)(MathRound(diff / 1800.0) * 1800);
   g_nyClose = (now == 7200 + (UsDst(TimeGMT()) ? 3600 : 0));
   g_offset = now;
  }

bool UsDst(const datetime utc)
  {
   MqlDateTime t;
   TimeToStruct(utc, t);
   datetime start = NthSunday(t.year, 3, 2) + 7 * 3600;  // 02:00 EST
   datetime end   = NthSunday(t.year, 11, 1) + 6 * 3600; // 02:00 EDT
   return(utc >= start && utc < end);
  }

datetime NthSunday(const int year, const int month, const int n)
  {
   MqlDateTime d;
   ZeroMemory(d);
   d.year = year;
   d.mon  = month;
   d.day  = 1;
   datetime first = StructToTime(d);
   MqlDateTime f;
   TimeToStruct(first, f);
   int offsetDays = (7 - f.day_of_week) % 7 + 7 * (n - 1);
   return(first + offsetDays * 86400);
  }

//+------------------------------------------------------------------+
//| Symbols                                                          |
//+------------------------------------------------------------------+
string SymbolType(const string sym)
  {
   string path = SymbolInfoString(sym, SYMBOL_PATH);
   StringToLower(path);
   if(StringFind(path, "crypto") >= 0)
      return("crypto");
   if(StringFind(path, "indic") >= 0 || StringFind(path, "index") >= 0)
      return("index");
   if(StringFind(path, "stock") >= 0 || StringFind(path, "share") >= 0 || StringFind(path, "equit") >= 0)
      return("stock");
   if(StringFind(path, "metal") >= 0 || StringFind(path, "energ") >= 0 || StringFind(path, "commod") >= 0)
      return("commodity");
   switch((ENUM_SYMBOL_CALC_MODE)SymbolInfoInteger(sym, SYMBOL_TRADE_CALC_MODE))
     {
      case SYMBOL_CALC_MODE_FOREX:
      case SYMBOL_CALC_MODE_FOREX_NO_LEVERAGE:
         return("forex");
      case SYMBOL_CALC_MODE_CFDINDEX:
         return("index");
      case SYMBOL_CALC_MODE_FUTURES:
      case SYMBOL_CALC_MODE_EXCH_FUTURES:
      case SYMBOL_CALC_MODE_EXCH_FUTURES_FORTS:
         return("futures");
      case SYMBOL_CALC_MODE_EXCH_STOCKS:
      case SYMBOL_CALC_MODE_EXCH_STOCKS_MOEX:
         return("stock");
      case SYMBOL_CALC_MODE_EXCH_BONDS:
      case SYMBOL_CALC_MODE_EXCH_BONDS_MOEX:
         return("bond");
      default:
         break;
     }
   if(StringFind(path, "forex") >= 0 || StringFind(path, "fx") >= 0)
      return("forex");
   return("cfd");
  }

//+------------------------------------------------------------------+
//| Minimal JSON. Requests arrive re-serialized by the relay as      |
//| compact, flat objects, so key lookup by `"key":` is sufficient.  |
//+------------------------------------------------------------------+
string JsonEscape(const string s)
  {
   string out = "";
   int n = StringLen(s);
   for(int i = 0; i < n; i++)
     {
      ushort c = StringGetCharacter(s, i);
      if(c == '"')
         StringAdd(out, "\\\"");
      else
         if(c == '\\')
            StringAdd(out, "\\\\");
         else
            if(c < 0x20)
               StringAdd(out, StringFormat("\\u%04x", c));
            else
               StringAdd(out, ShortToString(c));
     }
   return(out);
  }

int JsonValueStart(const string &json, const string key)
  {
   string pattern = "\"" + key + "\":";
   int p = StringFind(json, pattern);
   if(p < 0)
      return(-1);
   p += StringLen(pattern);
   int n = StringLen(json);
   while(p < n && StringGetCharacter(json, p) == ' ')
      p++;
   return(p);
  }

int HexDigit(const ushort c)
  {
   if(c >= '0' && c <= '9')
      return(c - '0');
   if(c >= 'a' && c <= 'f')
      return(c - 'a' + 10);
   if(c >= 'A' && c <= 'F')
      return(c - 'A' + 10);
   return(0);
  }

string JsonGetString(const string &json, const string key)
  {
   int p = JsonValueStart(json, key);
   if(p < 0 || StringGetCharacter(json, p) != '"')
      return("");
   string out = "";
   int n = StringLen(json);
   for(int i = p + 1; i < n; i++)
     {
      ushort c = StringGetCharacter(json, i);
      if(c == '"')
         return(out);
      if(c == '\\' && i + 1 < n)
        {
         ushort e = StringGetCharacter(json, ++i);
         if(e == 'n')
            StringAdd(out, "\n");
         else
            if(e == 't')
               StringAdd(out, "\t");
            else
               if(e == 'r')
                  StringAdd(out, "\r");
               else
                  if(e == 'u' && i + 4 < n)
                    {
                     ushort code = 0;
                     for(int k = 1; k <= 4; k++)
                        code = (ushort)(code * 16 + HexDigit(StringGetCharacter(json, i + k)));
                     StringAdd(out, ShortToString(code));
                     i += 4;
                    }
                  else
                     StringAdd(out, ShortToString(e));
         continue;
        }
      StringAdd(out, ShortToString(c));
     }
   return("");
  }

double JsonGetNumber(const string &json, const string key, const double fallback)
  {
   int p = JsonValueStart(json, key);
   if(p < 0)
      return(fallback);
   int n = StringLen(json);
   int e = p;
   while(e < n)
     {
      ushort c = StringGetCharacter(json, e);
      if((c >= '0' && c <= '9') || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E')
         e++;
      else
         break;
     }
   if(e == p)
      return(fallback);
   return(StringToDouble(StringSubstr(json, p, e - p)));
  }
//+------------------------------------------------------------------+
