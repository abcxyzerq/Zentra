//+------------------------------------------------------------------+
//| ZentraAlgo.mq5                                                     |
//| Runs the trades of the strategies Zentra executes: for each      |
//| strategy (one magic number) Zentra sends a target position, and  |
//| this Expert Advisor brings the real positions in line with it.   |
//| It also streams the market data the strategies read.             |
//|                                                                  |
//| Install: copy this file into MQL5\Experts (File > Open Data      |
//| Folder), compile it in MetaEditor, attach it to any one chart,   |
//| and allow Algo Trading (the EA's Common tab and the toolbar      |
//| button). It runs next to ZentraBridge and does not replace it.   |
//|                                                                  |
//| Protocol: newline-delimited JSON (UTF-8). The EA is the TCP      |
//| client because MQL5 sockets cannot listen; Zentra runs the       |
//| listener. Positions stay open when the connection drops.         |
//+------------------------------------------------------------------+
#property copyright "Zentra contributors"
#property version   "1.10"
#property description "Executes Zentra strategies: keeps each strategy's positions at the target"
#property description "Zentra sends, and streams symbols, history and live bars to Zentra."

#include <Trade\Trade.mqh>

enum ENUM_ZENTRA_TIME_MODE
  {
   ZENTRA_TIME_AUTO  = 0, // Auto-detect the server offset
   ZENTRA_TIME_FIXED = 1  // Use the fixed offset below
  };

input string              InpHost               = "127.0.0.1";    // Zentra host
input uint                InpPort               = 18767;          // Zentra algo port
input uint                InpTimerMs            = 100;            // Live polling interval (ms)
input ENUM_ZENTRA_TIME_MODE InpTimeMode           = ZENTRA_TIME_AUTO; // Server time conversion
input int                 InpFixedOffsetMinutes = 120;            // Fixed server offset from UTC (minutes)
input int                 InpMaxBars            = 50000;          // Max bars per history request
input uint                InpHistoryWaitMs      = 4000;           // Wait for history download (ms)
input long                InpMagicFrom          = 770000;         // Lowest strategy magic number
input long                InpMagicTo            = 779999;         // Highest strategy magic number
input double              InpMaxLots            = 1.0;            // Largest target volume (lots)
input bool                InpAllowTrading       = true;           // Allow trading
input uint                InpDeviation          = 20;             // Max slippage for market orders (points)

#define ZENTRA_PROTOCOL       1
#define ZENTRA_VERSION        "1.1"
#define ZENTRA_RETRY_MS       3000
#define ZENTRA_PING_MS        5000
#define ZENTRA_DETECT_MS      60000
#define ZENTRA_DEFAULT_BARS   2000
#define ZENTRA_CHUNK_BYTES    32768
#define ZENTRA_SEND_STALLS    500
#define ZENTRA_BARS_PER_SEND  1000

struct ZentraSub
  {
   string            symbol;
   string            tfKey;
   ENUM_TIMEFRAMES   tf;
   datetime          last;
   double            o, h, l, c;
   long              v;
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
CTrade  g_trade;
// The account the last hello described: a change is announced with a new hello.
string  g_helloAccount = "";

//+------------------------------------------------------------------+
//| Lifecycle                                                        |
//+------------------------------------------------------------------+
int OnInit()
  {
   if(InpMagicFrom > InpMagicTo)
     {
      Print("Zentra Algo: the lowest magic number is above the highest one");
      return(INIT_PARAMETERS_INCORRECT);
     }
   DetectServerTime();
   g_trade.SetDeviationInPoints(InpDeviation);
   g_trade.LogLevel(LOG_LEVEL_ERRORS);
   if(!EventSetMillisecondTimer(MathMax(InpTimerMs, 20)))
      return(INIT_FAILED);
   ShowStatus();
   return(INIT_SUCCEEDED);
  }

void OnDeinit(const int reason)
  {
   EventKillTimer();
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
   PrintFormat("Zentra Algo: connected to %s:%u", InpHost, InpPort);
   ShowStatus();
  }

// Positions are left as they are: a strategy's last target stays in force while Zentra is away.
void Disconnect(const string why)
  {
   if(g_socket != INVALID_HANDLE)
     {
      SocketClose(g_socket);
      g_socket = INVALID_HANDLE;
      if(why != "")
         PrintFormat("Zentra Algo: disconnected (%s)", why);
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
   PrintFormat("Zentra Algo: %s failed (error %d). Start Zentra, and add %s to "
               "Tools > Options > Expert Advisors > Allow WebRequest for listed URL.",
               where, err, InpHost);
   ShowStatus();
  }

void ShowStatus()
  {
   string state = g_socket != INVALID_HANDLE ? "connected" : "waiting for Zentra";
   Comment(StringFormat("Zentra Algo %s:%u - %s - %d live stream(s)\nMagic %I64d-%I64d, max %.2f lots%s",
                        InpHost, InpPort, state, ArraySize(g_subs), InpMagicFrom, InpMagicTo, InpMaxLots,
                        InpAllowTrading ? "" : " - trading off"));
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
                     if(op == "target")
                        OpTarget(id, line);
                     else
                        if(op == "positions")
                           OpPositions(id, line);
                        else
                           if(op == "flatten")
                              OpFlatten(id, line);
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

bool IsHedging()
  {
   return((ENUM_ACCOUNT_MARGIN_MODE)AccountInfoInteger(ACCOUNT_MARGIN_MODE) == ACCOUNT_MARGIN_MODE_RETAIL_HEDGING);
  }

void SendHello()
  {
   g_helloAccount = AccountKey();
   string s = "{\"ev\":\"hello\",\"algo\":true,\"protocol\":" + IntegerToString(ZENTRA_PROTOCOL)
              + ",\"version\":\"" + ZENTRA_VERSION
              + "\",\"login\":" + IntegerToString(AccountInfoInteger(ACCOUNT_LOGIN))
              + ",\"server\":\"" + JsonEscape(AccountInfoString(ACCOUNT_SERVER))
              + "\",\"currency\":\"" + JsonEscape(AccountInfoString(ACCOUNT_CURRENCY))
              + "\",\"connected\":" + (TerminalInfoInteger(TERMINAL_CONNECTED) ? "true" : "false")
              + ",\"hedging\":" + (IsHedging() ? "true" : "false")
              + ",\"offset\":" + IntegerToString(g_offset)
              + ",\"usDst\":" + (g_nyClose ? "true" : "false")
              + ",\"magicFrom\":" + IntegerToString(InpMagicFrom)
              + ",\"magicTo\":" + IntegerToString(InpMagicTo)
              + ",\"maxLots\":" + DoubleToString(InpMaxLots, 2)
              + ",\"trading\":" + (InpAllowTrading ? "true" : "false")
              + ",\"ops\":[\"bars\",\"symbols\",\"info\",\"subscribe\",\"unsubscribe\","
              + "\"target\",\"positions\",\"flatten\"]}";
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
   if(!ParseTimeframe(key, tf))
     {
      SendError(id, "unsupported-timeframe", key);
      return;
     }
   if(!SymbolSelect(sym, true))
     {
      SendError(id, "unknown-symbol", sym);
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
//| Strategy positions                                               |
//+------------------------------------------------------------------+
string Num(const double v, const int digits)
  {
   return(DoubleToString(v, digits));
  }

bool MagicInRange(const long magic)
  {
   return(magic >= InpMagicFrom && magic <= InpMagicTo);
  }

bool CheckMagic(const long id, const long magic)
  {
   if(MagicInRange(magic))
      return(true);
   SendError(id, "bad-magic", "Magic " + IntegerToString(magic) + " is outside "
             + IntegerToString(InpMagicFrom) + "-" + IntegerToString(InpMagicTo));
   return(false);
  }

bool CheckTradingOn(const long id)
  {
   if(InpAllowTrading)
      return(true);
   SendError(id, "trading-off", "Trading is turned off in the ZentraAlgo settings");
   return(false);
  }

double SnapTo(const double price, const double tick, const int digits)
  {
   if(price <= 0)
      return(0);
   return(NormalizeDouble(MathRound(price / tick) * tick, digits));
  }

// Decimal places of a volume step: 0.01 -> 2, 0.1 -> 1, 1 -> 0.
int VolumeDigits(const double step)
  {
   int d = 0;
   double s = step;
   while(d < 8 && MathAbs(s - MathRound(s)) > 1e-7)
     {
      s *= 10;
      d++;
     }
   return(d);
  }

double VolumeStep(const string sym)
  {
   double step = SymbolInfoDouble(sym, SYMBOL_VOLUME_STEP);
   if(step <= 0)
      step = SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN);
   return(step > 0 ? step : 0.01);
  }

// The nearest volume the symbol accepts: a whole number of steps, inside its min and max.
double NormalizeVolume(const string sym, const double volume)
  {
   double step = VolumeStep(sym);
   double vmin = SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN);
   double vmax = SymbolInfoDouble(sym, SYMBOL_VOLUME_MAX);
   double v = MathRound(volume / step) * step;
   if(v < vmin)
      v = vmin;
   if(vmax > 0 && v > vmax)
      v = vmax;
   return(NormalizeDouble(v, VolumeDigits(step)));
  }

bool TradeDone(const uint retcode)
  {
   return(retcode == TRADE_RETCODE_DONE || retcode == TRADE_RETCODE_DONE_PARTIAL || retcode == TRADE_RETCODE_PLACED
          || retcode == TRADE_RETCODE_NO_CHANGES);
  }

void AddAction(string &actions, const string action)
  {
   if(actions != "")
      StringAdd(actions, ",");
   StringAdd(actions, "\"" + JsonEscape(action) + "\"");
  }

// Answers a failed trade with its retcode and the actions that went through before it.
bool TradeOk(const long id, const bool sent, const string &actions)
  {
   uint retcode = g_trade.ResultRetcode();
   if(sent && TradeDone(retcode))
      return(true);
   SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":false,\"error\":\"trade-failed\",\"message\":\""
            + JsonEscape(g_trade.ResultRetcodeDescription() + " (" + IntegerToString(retcode) + ")")
            + "\",\"retcode\":" + IntegerToString(retcode)
            + ",\"actions\":[" + actions + "]}");
   return(false);
  }

bool CloseTicket(const long id, const ulong ticket, string &actions)
  {
   if(!PositionSelectByTicket(ticket))
      return(true);
   g_trade.SetTypeFillingBySymbol(PositionGetString(POSITION_SYMBOL));
   if(!TradeOk(id, g_trade.PositionClose(ticket), actions))
      return(false);
   AddAction(actions, "close " + IntegerToString((long)ticket));
   return(true);
  }

// The open positions of one magic number, on one symbol or (with "") on every symbol.
int CollectPositions(const string sym, const long magic, ulong &tickets[])
  {
   ArrayResize(tickets, 0);
   int total = PositionsTotal();
   for(int i = 0; i < total; i++)
     {
      ulong t = PositionGetTicket(i);
      if(t == 0)
         continue;
      if(PositionGetInteger(POSITION_MAGIC) != magic)
         continue;
      if(sym != "" && PositionGetString(POSITION_SYMBOL) != sym)
         continue;
      int n = ArraySize(tickets);
      ArrayResize(tickets, n + 1);
      tickets[n] = t;
     }
   return(ArraySize(tickets));
  }

// The selected position.
string PositionJson()
  {
   string sym = PositionGetString(POSITION_SYMBOL);
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   bool buy = PositionGetInteger(POSITION_TYPE) == POSITION_TYPE_BUY;
   return("{\"ticket\":" + IntegerToString(PositionGetInteger(POSITION_TICKET))
          + ",\"symbol\":\"" + JsonEscape(sym)
          + "\",\"magic\":" + IntegerToString(PositionGetInteger(POSITION_MAGIC))
          + ",\"side\":\"" + (buy ? "long" : "short")
          + "\",\"volume\":" + Num(PositionGetDouble(POSITION_VOLUME), 8)
          + ",\"price\":" + Num(PositionGetDouble(POSITION_PRICE_OPEN), digits)
          + ",\"sl\":" + Num(PositionGetDouble(POSITION_SL), digits)
          + ",\"tp\":" + Num(PositionGetDouble(POSITION_TP), digits)
          + ",\"profit\":" + Num(PositionGetDouble(POSITION_PROFIT), 2)
          + ",\"time\":" + IntegerToString(BarTimeMs((datetime)PositionGetInteger(POSITION_TIME), PERIOD_M1))
          + "}");
  }

// Brings the positions of one magic number on one symbol to the target, then answers with
// the resulting position and what was done. A target that already holds does nothing, so
// Zentra can resend it freely. An sl or tp of 0 means none: an existing one is removed.
// `entry` names the strategy signal behind the target (its bar time). Once a position opened
// for that signal has closed, by its stop, its target or by hand, the target is "spent": the
// EA stays flat until a target with another entry arrives.
// `pyramiding` (default 1) is how many positions the strategy may hold in one direction. Above
// 1, each target with a new entry on the side already held adds one position of `volume` while
// fewer are open, and positions are never resized: each keeps the size it opened with.
void OpTarget(const long id, const string &line)
  {
   long magic = (long)JsonGetNumber(line, "magic", -1);
   if(!CheckMagic(id, magic) || !CheckTradingOn(id))
      return;
   string sym = JsonGetString(line, "symbol");
   string side = JsonGetString(line, "side");
   if(side != "long" && side != "short" && side != "flat")
     {
      SendError(id, "bad-side", "Side must be long, short or flat: " + side);
      return;
     }
   if(!SymbolSelect(sym, true))
     {
      SendError(id, "unknown-symbol", sym);
      return;
     }
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double point = SymbolInfoDouble(sym, SYMBOL_POINT);
   double tick = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   if(tick <= 0)
      tick = point;
   double step = VolumeStep(sym);
   int vdigits = VolumeDigits(step);
   bool flat = side == "flat";
   bool wantLong = side == "long";
   double target = 0;
   if(!flat)
     {
      double raw = JsonGetNumber(line, "volume", 0);
      if(raw <= 0)
        {
         SendError(id, "bad-volume", "A long or short target needs a volume above 0");
         return;
        }
      target = NormalizeVolume(sym, raw);
      if(MathMax(raw, target) > InpMaxLots + 1e-9)
        {
         SendError(id, "too-large", "Volume " + Num(MathMax(raw, target), vdigits) + " is above the "
                   + Num(InpMaxLots, 2) + " lot limit");
         return;
        }
     }
   double sl = SnapTo(JsonGetNumber(line, "sl", 0), tick, digits);
   double tp = SnapTo(JsonGetNumber(line, "tp", 0), tick, digits);
   string comment = JsonGetString(line, "comment");
   long entry = (long)JsonGetNumber(line, "entry", 0);
   int pyramiding = (int)MathMax(1, MathMin(50, JsonGetNumber(line, "pyramiding", 1)));
   string entryKey = "ZentraAlgo." + IntegerToString(magic) + ".entry";
   bool hedging = IsHedging();
   // A netting account holds one position per symbol, so two magics cannot share a symbol.
   if(!hedging && !flat && PositionSelect(sym) && PositionGetInteger(POSITION_MAGIC) != magic)
     {
      SendError(id, "symbol-busy", sym + " already holds a position of magic "
                + IntegerToString(PositionGetInteger(POSITION_MAGIC)));
      return;
     }

   g_trade.SetExpertMagicNumber((ulong)magic);
   g_trade.SetTypeFillingBySymbol(sym);
   string actions = "";
   ulong tickets[];

   int n = CollectPositions(sym, magic, tickets);
   if(!flat && entry > 0 && n == 0 && GlobalVariableCheck(entryKey)
      && (long)GlobalVariableGet(entryKey) == entry)
     {
      SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"position\":null,\"actions\":[],\"spent\":true}}");
      return;
     }

   // Close what is on the wrong side, or everything for a flat target.
   for(int i = 0; i < n; i++)
     {
      if(!PositionSelectByTicket(tickets[i]))
         continue;
      bool isLong = PositionGetInteger(POSITION_TYPE) == POSITION_TYPE_BUY;
      if(flat || isLong != wantLong)
         if(!CloseTicket(id, tickets[i], actions))
            return;
     }

   if(!flat && pyramiding > 1)
     {
      if(!Pyramid(id, sym, magic, wantLong, side, target, entry, entryKey, pyramiding, hedging, step, vdigits, sl, tp, comment, actions))
         return;
     }
   else
      if(!flat)
     {
      // A hedging account keeps one position per strategy and symbol: close the extras.
      n = CollectPositions(sym, magic, tickets);
      for(int i = 1; i < n; i++)
         if(!CloseTicket(id, tickets[i], actions))
            return;
      ulong keep = 0;
      double have = 0;
      if(n > 0 && PositionSelectByTicket(tickets[0]))
        {
         keep = tickets[0];
         have = PositionGetDouble(POSITION_VOLUME);
        }
      double half = step / 2;
      if(keep > 0 && have > target + half)
        {
         double cut = NormalizeDouble(have - target, vdigits);
         bool sent;
         if(hedging)
            sent = g_trade.PositionClosePartial(keep, cut);
         else
            // An opposite deal shrinks a netting position; its stops are set again below.
            sent = wantLong ? g_trade.Sell(cut, sym, 0, 0, 0, comment) : g_trade.Buy(cut, sym, 0, 0, 0, comment);
         if(!TradeOk(id, sent, actions))
            return;
         AddAction(actions, "reduce " + IntegerToString((long)keep) + " " + Num(cut, vdigits));
        }
      else
         if(keep > 0 && have < target - half)
           {
            if(hedging)
              {
               // Adding would open a second position; reopen at the full size instead.
               if(!CloseTicket(id, keep, actions))
                  return;
               keep = 0;
              }
            else
              {
               double add = NormalizeDouble(target - have, vdigits);
               bool sent = wantLong ? g_trade.Buy(add, sym, 0, sl, tp, comment) : g_trade.Sell(add, sym, 0, sl, tp, comment);
               if(!TradeOk(id, sent, actions))
                  return;
               AddAction(actions, "add " + side + " " + Num(add, vdigits));
              }
           }
      if(keep == 0)
        {
         bool sent = wantLong ? g_trade.Buy(target, sym, 0, sl, tp, comment) : g_trade.Sell(target, sym, 0, sl, tp, comment);
         if(!TradeOk(id, sent, actions))
            return;
         AddAction(actions, "open " + side + " " + Num(target, vdigits));
        }
     }

   string position = "null";
   n = CollectPositions(sym, magic, tickets);
   // Every position of the strategy follows its stops, pyramided ones included.
   for(int i = 0; !flat && i < n; i++)
     {
      if(!PositionSelectByTicket(tickets[i]))
         continue;
      if(MathAbs(PositionGetDouble(POSITION_SL) - sl) > point / 2
         || MathAbs(PositionGetDouble(POSITION_TP) - tp) > point / 2)
        {
         if(!TradeOk(id, g_trade.PositionModify(tickets[i], sl, tp), actions))
            return;
         AddAction(actions, "modify " + IntegerToString((long)tickets[i]));
        }
     }
   if(!flat && n > 0 && PositionSelectByTicket(tickets[0]))
     {
      if(PositionSelectByTicket(tickets[0]))
         position = PositionJson();
      // Kept by the terminal across restarts, so a restarted Zentra cannot reopen it either.
      if(entry > 0)
         GlobalVariableSet(entryKey, (double)entry);
     }
   SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"position\":" + position
            + ",\"actions\":[" + actions + "]}}");
  }

// The side held with room for `pyramiding` positions: opens the first, or adds one for a new
// entry while fewer are open. A resent target (same entry) never adds. False after an error
// was answered.
bool Pyramid(const long id, const string sym, const long magic, const bool wantLong, const string side,
             const double target, const long entry, const string entryKey, const int pyramiding,
             const bool hedging, const double step, const int vdigits, const double sl, const double tp,
             const string comment, string &actions)
  {
   ulong tickets[];
   int n = CollectPositions(sym, magic, tickets);
   double half = step / 2;
   // More than the strategy may hold (pyramiding lowered): close the newest extras.
   if(hedging)
      for(int i = n - 1; i >= pyramiding; i--)
         if(!CloseTicket(id, tickets[i], actions))
            return(false);
   n = CollectPositions(sym, magic, tickets);
   int layers = n;
   if(!hedging && n > 0 && PositionSelectByTicket(tickets[0]))
     {
      double have = PositionGetDouble(POSITION_VOLUME);
      double most = target * pyramiding;
      if(have > most + half)
        {
         double cut = NormalizeDouble(have - most, vdigits);
         bool cutSent = wantLong ? g_trade.Sell(cut, sym, 0, 0, 0, comment) : g_trade.Buy(cut, sym, 0, 0, 0, comment);
         if(!TradeOk(id, cutSent, actions))
            return(false);
         AddAction(actions, "reduce " + Num(cut, vdigits));
         have = most;
        }
      layers = (int)MathFloor(have / target + 1e-6);
     }
   bool fresh = entry > 0 && (!GlobalVariableCheck(entryKey) || (long)GlobalVariableGet(entryKey) != entry);
   if(n > 0 && (!fresh || layers >= pyramiding))
      return(true);
   bool sent = wantLong ? g_trade.Buy(target, sym, 0, sl, tp, comment) : g_trade.Sell(target, sym, 0, sl, tp, comment);
   if(!TradeOk(id, sent, actions))
      return(false);
   AddAction(actions, (n > 0 ? "add " : "open ") + side + " " + Num(target, vdigits));
   return(true);
  }

// The strategies' positions: every magic in the algo range, or only the magics listed.
void OpPositions(const long id, const string &line)
  {
   long magics[];
   bool listed = JsonGetLongArray(line, "magics", magics) >= 0;
   string out = "{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":[";
   bool first = true;
   int total = PositionsTotal();
   for(int i = 0; i < total; i++)
     {
      ulong t = PositionGetTicket(i);
      if(t == 0)
         continue;
      long magic = PositionGetInteger(POSITION_MAGIC);
      bool wanted = false;
      if(!listed)
         wanted = MagicInRange(magic);
      else
         for(int k = 0; k < ArraySize(magics) && !wanted; k++)
            wanted = magics[k] == magic;
      if(!wanted)
         continue;
      if(!first)
         StringAdd(out, ",");
      first = false;
      StringAdd(out, PositionJson());
     }
   StringAdd(out, "]}");
   SendLine(out);
  }

void OpFlatten(const long id, const string &line)
  {
   long magic = (long)JsonGetNumber(line, "magic", -1);
   if(!CheckMagic(id, magic) || !CheckTradingOn(id))
      return;
   g_trade.SetExpertMagicNumber((ulong)magic);
   string actions = "";
   ulong tickets[];
   int n = CollectPositions("", magic, tickets);
   for(int i = 0; i < n; i++)
      if(!CloseTicket(id, tickets[i], actions))
         return;
   SendLine("{\"id\":" + IntegerToString(id) + ",\"ok\":true,\"data\":{\"actions\":[" + actions + "]}}");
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
   if(!ParseTimeframe(key, tf) || FindSub(sym, key) >= 0 || !SymbolSelect(sym, true))
      return;
   int n = ArraySize(g_subs);
   ArrayResize(g_subs, n + 1);
   g_subs[n].symbol = sym;
   g_subs[n].tfKey  = key;
   g_subs[n].tf     = tf;
   g_subs[n].last   = 0;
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

// A flat array of integers such as [770001,770002]. Returns -1 when the key is missing
// or not an array (null included), else the count read into `out`.
int JsonGetLongArray(const string &json, const string key, long &out[])
  {
   ArrayResize(out, 0);
   int p = JsonValueStart(json, key);
   if(p < 0 || StringGetCharacter(json, p) != '[')
      return(-1);
   int close = StringFind(json, "]", p);
   if(close < 0)
      return(-1);
   string parts[];
   int k = StringSplit(StringSubstr(json, p + 1, close - p - 1), ',', parts);
   for(int i = 0; i < k; i++)
     {
      StringTrimLeft(parts[i]);
      StringTrimRight(parts[i]);
      if(StringLen(parts[i]) == 0)
         continue;
      int n = ArraySize(out);
      ArrayResize(out, n + 1);
      out[n] = StringToInteger(parts[i]);
     }
   return(ArraySize(out));
  }
//+------------------------------------------------------------------+
