# Script library, script editor and backtest panel — design

Date: 2026-12-13. Status: draft for approval.

## Intent

Zentra can already run indicator and strategy scripts written in JavaScript, but the UI around
them is a bare first pass: scripts live only in the Script panel's list, the editor is a plain
textarea that saves on every keystroke, and a strategy's backtest is one line of text computed
over whatever bars the chart happens to have loaded. The user wants the scripts to feel like a
first-class part of the app:

1. Find, add, open, favorite and delete their own scripts from the Indicators dialog.
2. Write them in a real code editor with an explicit save.
3. Backtest a strategy over a range they choose and read the result visually.

## Goals

- The Indicators dialog gets a left navigation with two tabs: **My scripts** (the user's saved
  scripts) and **Built-in** (today's list). A My scripts row adds the script to the chart on click
  and offers favorite (star), open in editor (`{}`) and delete (trash) on hover.
- The Script panel gets a header bar like a code editor's: script name with a dropdown, Add to
  chart / Update on chart, Save with an unsaved marker; the editor shows line numbers and
  JavaScript syntax highlighting.
- A **Backtest** panel in the right rail: pick a strategy and a date range, run it on the active
  chart's symbol and timeframe, and see summary tiles, an equity / drawdown curve, a long/short
  breakdown, a returns distribution and the trade list.

## Non-goals

- Publishing or sharing scripts, a minimap, parameter optimization or sweeps, Monte Carlo,
  multi-symbol backtests, comparing or saving backtest runs, commission models beyond the
  symbol's spread.
- Changing how live algo trading works (the Start/Stop live row keeps its behavior).

## Anti-goals

- Losing code: a crash or a closed window must never drop edits the user made but did not save.
- Regressing the library: a Vela host that registers no picker tab sees exactly today's dialog.
- Blocking the UI while a long range loads or runs.

## Decisions taken with the user

| Question | Decision |
|---|---|
| How the dialog gets a My scripts tab | A generic tab seam in Vela's indicator picker; Zentra contributes the tab |
| Editor | CodeMirror 6 (new dependency, desktop only) |
| Where backtest bars come from | The panel loads the chosen range from the chart's data provider, independent of the chart |
| Saving | Explicit Save (button and Ctrl+S); unsaved edits survive as a draft |

## Approaches considered

**Dialog.** (a) A tab seam in the library picker — chosen: keeps the On chart section, the
indicator templates menu and the `/` shortcut, and other hosts are unaffected. (b) Override the
`indicators` topbar slot with a Zentra-only dialog — rejected: an override removes the shared
picker, and with it the templates menu, and Zentra would rebuild the built-in list itself.

**Editor.** (a) CodeMirror 6 — chosen: line numbers, highlighting, undo history, search/replace,
bracket matching and folding come tested. (b) A textarea over a highlighted `<pre>` — rejected:
no search, and the two layers drift on long files.

**Backtest data.** (a) Load the range from the provider — chosen: any range the terminal has,
independent of the chart's view. (b) Only the chart's loaded bars — rejected: the range could not
reach past what the chart scrolled to.

## Design

### 1. Picker tab seam (library, `src/widget`)

A new contribution, registered like the others in `src/widget/contributions.ts` and exported
from `src/plugin.ts`:

```ts
interface IndicatorPickerTabRow { id: string; name: string; favorite?: boolean; badge?: string }
interface IndicatorPickerTabAction { id: string; icon: string; title: MessageLike }
interface IndicatorPickerTabDescriptor {
    id: string;
    title: MessageLike;
    icon?: string;
    /** Nav heading the tab sits under (tabs with the same heading group together). */
    section?: MessageLike;
    order?: number;
    rows(ctx: WidgetContext): readonly IndicatorPickerTabRow[];
    onSelect(ctx: WidgetContext, rowId: string): void;
    /** Present: rows show a star; a click calls it with the new state. */
    onFavorite?(ctx: WidgetContext, rowId: string, on: boolean): void;
    actions?: readonly IndicatorPickerTabAction[];
    onAction?(ctx: WidgetContext, rowId: string, actionId: string): void;
    empty?: { title: MessageLike; text?: MessageLike; action?: { label: MessageLike; run(ctx: WidgetContext): void } };
    /** Call `changed` when rows would read differently; returns the unsubscribe. */
    subscribe?(ctx: WidgetContext, changed: () => void): () => void;
}
registerIndicatorPickerTab(desc): () => void
```

Picker behavior:

- No tab registered: the dialog renders as today (no navigation).
- One or more: a left navigation lists the contributed tabs (by `order`, grouped under their
  `section`), then the built-in tab ("Indicators" under "Built-in"), which holds today's On chart
  card and library. The right side shows the active tab; the search box filters the active tab.
- The dialog reopens on the tab used last in the session; the first open shows the first tab.
- Rows: favorites first, then by name. A row click calls `onSelect`; star and action buttons show
  on hover and on keyboard focus, the star stays visible when on. After any callback the picker
  re-reads `rows`.
- On a phone-width layout the navigation becomes a row of tabs above the list.
- The picker receives the workspace's `WidgetContext` (`VelaWorkspace.context()`), so the
  descriptor follows the "everything from the context" rule.

### 2. Script store (`desktop/shell/script-store.ts`)

One module owns saved scripts so the panel, the picker tab and the backtest panel agree:

- `SavedScript { id, name, source, favorite?, updatedAt }` in `localStorage` `zentra.scripts`
  (existing key and shape, new fields optional — old data loads unchanged).
- Drafts: unsaved editor text per script in `zentra.scripts.drafts`, written as the user types,
  cleared on save. A script with a draft shows as unsaved.
- `list()`, `get(id)`, `save(script)`, `remove(id)`, `setFavorite(id, on)`, `draft(id)`,
  `setDraft(id, source)`, `on(change)`, and `open(id)` — a request the Script panel listens to.
- A `storage` event re-reads, so a pop-out window sees saves from the main window.
- `isStrategy(source)` — a `/\bstrategy\s*\(/` test, used to list strategies in the backtest
  panel. shortcut: a comment containing `strategy(` misleads it.

### 3. My scripts tab (`desktop/shell/script-library.ts`)

Contributes the picker tab "My scripts" under "Personal", icon `desktop-script`:

- Rows: every saved script, `favorite` from the store, badge `strategy` for strategies.
- Select: adds the saved source to the active chart through `ctx.addIndicator` (the same id
  scheme `script:<id>` the panel uses), or updates it when it is already there.
- `{}` (Open in editor): `ctx.togglePanel('desktop.script', true)` then `store.open(id)`; closes
  the dialog.
- Trash: a kit `Dialog` (host `ctx.host`) asks "Delete <name>? This cannot be undone." A deleted
  script stays on charts that already show it (its code rides the layout).
- Empty state: "No personal scripts yet" with a "Create script" button that opens the Script
  panel on a new script.

### 4. Script panel (`desktop/shell/script-panel.ts`, rewritten UI)

```
┌──────────────────────────────────────────────────────────────┐
│ ∿ My EMA ⌄   ● │ ▷ Add to chart │ Save │                    ⋯ │
├──────────────────────────────────────────────────────────────┤
│  1 │ indicator('My EMA', { overlay: true });                 │
│  2 │                                                         │
│  3 │ const length = input('length', 20, …);                  │
├──────────────────────────────────────────────────────────────┤
│ Added to the chart.                       Ctrl+S · Ctrl+Enter │
│ Live: not running            [Start live]                    │
└──────────────────────────────────────────────────────────────┘
```

- Name button opens a kit dropdown menu: the scripts (favorites first, current checked), then
  New indicator, New strategy, Rename…, Delete. Rename turns the title into an input.
- `●` shows when the editor differs from the saved source. Save (and Ctrl+S) saves.
- Add to chart / Update on chart saves first, then adds or updates — what runs is always what is
  saved.
- Switching scripts keeps the other script's draft.
- CodeMirror 6 (`codemirror` basic setup + `@codemirror/lang-javascript`), themed from the Vela
  CSS variables so the dark, light and emerald themes apply. Key events stop at the editor so
  chart shortcuts do not fire while typing.
- A run error shows in the status line; when the message names a line, that line is marked.
- For a strategy, the old one-line backtest is replaced by "Backtest →", which opens the
  Backtest panel with this strategy selected.
- The live row keeps its current behavior (two-press start).

### 5. Backtest engine change (`desktop/algo/backtest.ts`)

`runBacktest` gains `start?: number` (a bar time): bars before it only warm the script's
indicators — no trade is placed, and equity is recorded from the first bar at or after it.
The panel loads extra warm-up bars before the range for this (300 bars).

### 6. Backtest panel (`desktop/shell/backtest-panel.ts`, `desktop/algo/backtest-report.ts`)

Right-rail panel "Backtest", placement `column`, maximizable, like the Journal.

Toolbar: strategy select (saved strategies; default the one on the active chart, else the last
used), range presets (1M, 3M, 6M, 1Y, Custom with from/to date pickers), starting balance
(default 10 000), the active chart's symbol and timeframe as text, Run. While running: progress
text and Cancel.

Run: resolve the chart's provider and ticker, `getBars` for the range plus warm-up, run the script
in the existing worker runner, then `runBacktest` with the symbol's spec (the same lookup the
engine uses) and `start`. Inputs come from the strategy's instance on the active chart when it is
there, else the script's defaults. Results are not re-run automatically; the header says what was
run and when.

Report (`backtest-report.ts` is pure and unit-tested; the panel only renders):

- Tiles: Net P&L (money and % of balance), Max drawdown (money and %), Profitable trades
  (% and wins/total), Profit factor.
- Curve: Performance (equity) / Drawdown toggle, kit line chart.
- Breakdown: gross profit, gross loss, expectancy, average win/loss, longest streaks, average hold;
  Long vs Short net and counts.
- Returns distribution: kit bar chart of trade returns in % of balance, losers and winners.
- Trades: kit data table (side, entry/exit time and price, volume, P&L, exit reason); clicking a
  row moves the active chart to that trade.
- Reuse: trades are mapped to the journal's trade shape so `journalStats` and `breakdown` compute
  the figures, and the journal's card and tile styles are reused.

## Constraints

- Library rules apply to the seam: `msg()` for its text, explicit `host` for kit components, no
  English keys in logic, boundary lint stays green.
- CodeMirror is a dependency of the desktop app only; the library packages must not import it.
- The worker runner stops a run after 5 s; a long range of 1-minute bars may hit it. The panel
  shows that error as is.
- MT5 history loads in windows and stalls about 4 s before a timeframe's oldest bar; long ranges
  are slow by nature, hence the progress text and Cancel.

## Testing

- Unit: picker seam (no tab = old DOM; tabs render nav, rows, star/action callbacks, re-read after
  callback); script store (load old data, draft/save, favorite, remove, `isStrategy`);
  `runBacktest` `start`; report figures and histogram.
- Browser (`npm run desktop:web:dev`): open the dialog, switch tabs, add/favorite/delete a script,
  open it in the editor; edit, see the unsaved marker, Ctrl+S; run a backtest and check the tiles
  and charts render with real sizes.
- Gate: typecheck, lint, test, build.

## Calls made without the user (check these)

- New indicator / New strategy open an unsaved "Untitled script" from a template; it joins My
  scripts on its first Save. With no saved scripts the panel opens on such a script.
- Deleting the script open in the editor switches the editor to the first remaining script.
- The backtest panel is registered in pop-out windows too (side panels are global); it backtests
  the chart in front of the window it sits in.
- Desktop UI text stays plain English like the rest of `desktop/`; only the library seam uses
  `msg()`.

## Left to the builder

Exact spacing, icons and colors (follow the reference screenshots and the journal's styles);
how the date pickers sit in the toolbar; histogram bucket width.
