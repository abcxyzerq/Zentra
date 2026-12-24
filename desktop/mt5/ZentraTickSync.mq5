//+------------------------------------------------------------------+
//| ZentraTickSync.mq5                                               |
//| A helper ZentraBridge embeds and runs for each symbol. It brings |
//| the current month's ticks of its symbol into the terminal, then  |
//| marks the month ready in a temporary terminal global variable.   |
//|                                                                  |
//| It is an indicator because there CopyTicks answers at once and   |
//| downloads in the background, where in an Expert Advisor it waits |
//| up to 45 seconds and every request queued behind it waits too.   |
//| Without a chart it has no timer and runs only when it loads and  |
//| when its symbol ticks, so ZentraBridge reloads it every few      |
//| seconds until the month is in.                                   |
//| Compiling ZentraBridge builds it in; it needs no chart of its own.|
//+------------------------------------------------------------------+
#property copyright "Zentra contributors"
#property version   "1.00"
#property indicator_chart_window
#property indicator_buffers 0
#property indicator_plots   0

// ZentraBridge reads the same name and month: keep the two in step.
string Flag()
  {
   return("ZentraTicks." + _Symbol);
  }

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

// The terminal has a tick when CopyTicks answers without an error. An empty range never
// counts as synchronized, so each probe asks for one tick that exists.
bool Synced(const ulong from)
  {
   MqlTick t[];
   ResetLastError();
   return(CopyTicks(_Symbol, t, COPY_TICKS_ALL, from, 1) > 0 && GetLastError() == 0);
  }

// Asks for the month's first tick and the latest one: the first ask starts the download.
void Check()
  {
   ulong month = MonthStartMs();
   string flag = Flag();
   if(GlobalVariableCheck(flag) && (ulong)GlobalVariableGet(flag) == month / 1000)
      return;
   ulong last = (ulong)SymbolInfoInteger(_Symbol, SYMBOL_TIME_MSC);
   if(!Synced(month) || !Synced(last > month + 60000 ? last - 60000 : month))
      return;
   GlobalVariableTemp(flag);
   GlobalVariableSet(flag, (double)(month / 1000));
   PrintFormat("Zentra ticks: %s has this month's ticks", _Symbol);
  }

int OnInit()
  {
   return(INIT_SUCCEEDED);
  }

int OnCalculate(const int rates_total, const int prev_calculated, const int begin, const double &price[])
  {
   Check();
   return(rates_total);
  }
