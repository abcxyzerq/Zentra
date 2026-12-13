# Script library, editor and backtest panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** My scripts tab in the Indicators dialog, a code-editor Script panel with explicit save, and a Backtest panel with range selection and a visual report.

**Architecture:** A generic tab seam in Vela's `IndicatorPicker` (registry in `src/widget/contributions.ts`), a desktop script store shared by three desktop modules (My scripts tab, Script panel, Backtest panel), and a pure backtest report module the panel renders with vela-ui kit charts.

**Tech Stack:** TypeScript, vela-ui kit, CodeMirror 6 (`codemirror`, `@codemirror/lang-javascript`), vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-13-script-library-backtest-design.md`

## Global Constraints

- Library code (`src/`): `msg('widget.indicatorPicker.<key>', 'English')` for text, explicit `host` for kit components, CSS in `@layer vela.chrome`, `[hidden]`-safe displays.
- CodeMirror is imported only from `desktop/`; never from `src/` or `packages/`.
- Storage keys: `zentra.scripts` (existing shape stays loadable), `zentra.scripts.drafts`, `zentra.backtest`.
- Script indicator ids on charts stay `script:<scriptId>`.
- Warm-up: 300 bars before the range start. Default balance 10 000.
- No commits until the user approves (AGENTS.md overrides the plan's commit steps).

## Review Focus

- Old `zentra.scripts` data without `favorite`/`updatedAt` → loads, nothing lost (store test).
- A draft for a script that was since deleted → ignored, no crash (store test).
- Range with no bars / strategy that never trades → empty report, tiles show `—`, no NaN (report test).
- Picker with no registered tab → same DOM as today: no nav element (picker test).
- Deleting the script open in the editor → editor moves to another script; with none left, opens an unsaved template (browser check).

---

### Task 1: Picker tab seam

**Files:**
- Modify: `src/widget/contributions.ts` (descriptor types, `registerIndicatorPickerTab`, `unregisterIndicatorPickerTab`, `indicatorPickerTabs()`)
- Modify: `src/widget/indicator-picker.ts` (nav + tab rendering)
- Modify: `src/workspace/VelaWorkspace.ts` (pass `tabs` and `context`; `sync()` on tab `subscribe`)
- Modify: `src/plugin.ts`, `src/widget/index.ts` (exports)
- Test: `test/indicator-picker-tabs.test.ts`

**Interfaces:**
- Produces: `IndicatorPickerTabDescriptor`, `IndicatorPickerTabRow`, `IndicatorPickerTabAction` exactly as in the spec §1; `registerIndicatorPickerTab(desc): () => void`; `IndicatorPickerOptions.tabs?: () => readonly IndicatorPickerTabDescriptor[]`, `IndicatorPickerOptions.context?: () => WidgetContext`.
- Built-in tab id `'builtin'`; nav buttons `.vela-ip-nav [data-tab]`, rows `.vela-ip-row[data-row]`, star `.vela-ip-star`, actions `.vela-ip-action[data-action]`.

- [ ] Test: no tabs → no `.vela-ip-nav`, library rows render as before.
- [ ] Test: one tab → nav lists it, then "Indicators"; first open shows the contributed tab; rows sorted favorites first then name; row click → `onSelect(ctx, id)`; star click → `onFavorite(ctx, id, true)` and not `onSelect`; action click → `onAction(ctx, id, 'edit')`; rows re-read after a callback; search filters the active tab; empty rows → empty state title + action button calls `run(ctx)`.
- [ ] Test: switching to Indicators shows the On chart card + library; reopen keeps the last tab.
- [ ] Implement; run `npx vitest run test/indicator-picker-tabs.test.ts` → PASS.

### Task 2: Script store

**Files:**
- Create: `desktop/shell/script-store.ts`
- Test: `test/desktop-script-store.test.ts`

**Interfaces:**
- Produces: `SavedScript { id: string; name: string; source: string; favorite?: boolean; updatedAt?: number }`; `scriptStore` with `list(): SavedScript[]` (favorites first, then name), `get(id)`, `save(s: SavedScript)`, `remove(id)`, `setFavorite(id, on)`, `draft(id): string | undefined`, `setDraft(id, source | undefined)`, `on(fn: () => void): () => void`, `onOpen(fn: (id: string | null) => void)`, `open(id: string | null)` (null = new script); `isStrategy(source: string): boolean`; `scriptIndicatorId(id): string`.

- [ ] Tests: old data loads; save sets `updatedAt` and clears the draft; favorite ordering; remove drops the draft; draft for unknown id ignored by `list`; `isStrategy` true for `strategy('x')`, false for `indicator('x')`.
- [ ] Implement over `readJson`/`writeJson`; `window` `storage` event re-reads and emits.

### Task 3: My scripts tab

**Files:**
- Create: `desktop/shell/script-library.ts` (`registerScriptLibrary(): void`)
- Modify: `desktop/shell/workspace.ts` (call it)

- [ ] Rows from `scriptStore.list()`, badge `strategy`; select → add or `updateCode`; actions `edit` (`{}` icon `desktop-code-braces`) and `delete` (trash) with a kit `Dialog` confirm; `onFavorite` → `setFavorite`; empty state "No personal scripts yet" / "Create script" → open panel on new script; `subscribe` → `scriptStore.on`.
- [ ] Browser check in Task 7.

### Task 4: Script panel

**Files:**
- Modify: `desktop/shell/script-panel.ts` (UI rewrite; engine + persistence registration unchanged)
- Create: `desktop/shell/code-editor.ts` (`createCodeEditor(parent, { doc, onChange, onSave, onRun }): { view, setDoc(text), getDoc(), markLine(n | null), destroy() }`)
- Modify: `package.json` (devDependencies `codemirror`, `@codemirror/lang-javascript`)

- [ ] Header: name menu (kit dropdown menu: scripts, New indicator, New strategy, Rename…, Delete), unsaved dot, Add/Update, Save; footer status + live row; "Backtest →" for strategies opens `desktop.backtest` with the strategy selected (`backtestRequest` emitter in the store module: `scriptStore.openBacktest(id)`).
- [ ] Draft on edit, Save/Ctrl+S, Add saves first, Ctrl+Enter runs; error line marked when the message has `line N`.

### Task 5: Backtest `start` option

**Files:**
- Modify: `desktop/algo/backtest.ts` (`BacktestOptions.start?: number`)
- Test: `test/desktop-algo-backtest.test.ts`

- [ ] Test: a long signal on bar 1 with `start` = bar 3 time opens no trade before bar 3; `equity.length` = bars from start.
- [ ] Implement: skip trading while `bar.time < start`; also add `equityTime: number[]` to the result.

### Task 6: Backtest report + panel

**Files:**
- Create: `desktop/algo/backtest-report.ts` (`backtestReport(result: BacktestResult, balance: number, symbol: string): BacktestReport`)
- Create: `desktop/shell/backtest-panel.ts` (`registerBacktestPanel(specOf: SpecLookup): void`)
- Modify: `desktop/shell/workspace.ts`
- Test: `test/desktop-backtest-report.test.ts`

**Interfaces:**
- `BacktestReport { trades: JournalTrade[]; stats: JournalStats; netPct: number | null; maxDrawdown: number; maxDrawdownPct: number | null; equity: Array<{x,y}>; drawdown: Array<{x,y}>; returns: Array<{ label: string; value: number }>; sides: BreakdownRow[]; grossProfit: number; grossLoss: number }`.

- [ ] Tests: two trades (+100, −50) on 10 000 → net 50, netPct 0.005, PF 2, win rate 0.5; empty result → stats.trades 0, netPct 0, returns empty, no NaN.
- [ ] Panel: toolbar (strategy select, range presets + dates, balance, symbol·tf, Run/Cancel), loads `getBars` via the chart's provider, runs `createScriptRunner().run`, `runBacktest(..., { start })`, renders tiles, curve toggle, breakdown, returns bar chart, trades table; row click → `chart.setVisibleRange` around the trade.

### Task 7: Gate, browser verification, changelog, docs

- [ ] `npm run typecheck`, `npm run lint`, `npm test`, `npm run build` all green.
- [ ] `npm run desktop:web:dev`; probe the dialog tabs, editor, backtest panel with computed sizes.
- [ ] `CHANGELOG.md` `[Unreleased]` entries; update `desktop/docs/indicator-scripts.md`, `desktop/docs/algo-trading.md` backtest sections; `npm run i18n:extract`.
