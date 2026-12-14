# GEMINI.md

This file provides repository context and working conventions for Gemini / Antigravity when working in this codebase.

> **Note:** `AGENTS.md` defines the full working loop, four-way gate, verification standards, code ground rules, changelog format, and commit discipline. All rules in `AGENTS.md` apply in full.

## Workflow

1. Read the relevant code before editing.
2. Plan complex changes before running tools.
3. Define what done looks like before you start.
4. Keep `GEMINI.md` short. Record recurring mistakes.
5. Use subagents only when they reduce main context.
6. Give yourself a concrete way to verify the result.
7. Run the checks. Fix failures before moving on.
8. Report what changed and what was actually verified.

## Project Overview

**Zentra** (`package.json` name: `zentra`, v0.10.2) is a desktop charting and trading application for MetaTrader 5, built as a Tauri app on a fork of the **Vela** charting library by LuxAlgo (Apache-2.0).

## Repository Structure

- `src/` — Core **Vela** charting library:
  - `Vela.ts`, `index.ts`, `browser.ts`, `plugin.ts` — composition root and public entry points.
  - `core/` — headless, environment-agnostic core (no `window`/`history`/`location` assumptions).
  - `renderers/` — native canvas/WebGL rendering layers.
  - `chart-types/` — chart type implementations.
  - `data/` — data providers (including `./providers/mt5`).
  - `state/` — chart state management.
  - `ui/` — UI integration layer (never imports engine internals).
  - `widget/` & `workspace/` — batteries-included widget and multi-chart workspace.
  - `locales/` — i18n message files.
- `packages/vela-ui/` — `@luxalgo/vela-ui` workspace package (vanilla UI kit components, one file per component under `src/components/<name>.ts`, CSS in `@layer vela.ui`).
- `desktop/` — **Zentra** desktop application UI:
  - `app.ts` and `popout-window.ts` wire modules together and build charts through `desktop/shell/workspace.ts` so pop-out windows have every tool a tab has.
  - `agent/`, `algo/`, `indicators/`, `journal/`, `mt5/`, `replay/`, `shell/`, `trading/`, `lib/`, `sounds/` — desktop feature modules.
  - `README.md` — layout and right-sidebar panel conventions (checked in part by `test/desktop-panel-rules.test.ts`).
- `src-tauri/` — Tauri Rust backend (e.g., `src-tauri/src/journal.rs` for Zentra Journal storage and one-time migration from legacy `journal.db`).
- `playground/` — Vite dev playground importing Vela directly from `src/` for live browser verification.
- `test/` — Vitest test suite (`src/**/*.test.ts`, `test/**/*.test.{ts,mjs}`).
- `docs/` & `skills/` — User/contributor documentation and Agent Skills (`scripts/check-skills.mjs` validates skills during `npm test`).

## Key Architecture & Ground Rules

- **Headless core:** `src/core/` must remain environment-agnostic. Browser glue (URL state, persistence, keyboard) belongs in `src/widget/` or `desktop/`.
- **No Pine Script engine:** `pinets` is banned by ESLint ACL. Zentra runs no Pine scripts; all indicators are built in.
- **Layer boundaries:** `src/ui/` never imports engine internals; `src/core/` never imports `src/ui/`.
- **UI kit (`@luxalgo/vela-ui`):** Components built before their trigger is in the DOM need an explicit `host` (otherwise `closest()` portals to `<body>` outside theme variables). Root `display` rules must use `:where(:not([hidden]))` so `[hidden]` works.
- **i18n:** User-facing strings use `msg('area.component.key', 'English')`. Run `npm run i18n:extract` after adding new strings.
- **Language & naming:** All code, comments, commits, and docs are in English. Never name other charting products in code, comments, or commit messages.

## Common Commands

```sh
npm ci
npm run typecheck            # tsc --noEmit
npm run lint                 # eslint . (boundary ACLs) + CSS lint
npm test                     # vitest run
npx vitest run test/<name>.test.ts
npm run build                # builds @luxalgo/vela-ui, then tsup
npm run playground           # library playground at http://localhost:5190
npm run desktop:web:dev      # desktop UI in browser at http://localhost:5191
npm run desktop              # tauri dev (requires Rust + Tauri prerequisites)
npm run desktop:package      # tauri build -> src-tauri/target/release/bundle/
npm run i18n:extract         # extract msg() strings
npm run new-component        # scaffold a vela-ui component
```

## The Four-Way Gate

Before considering any code change complete, all four checks must pass:
1. `npm run typecheck`
2. `npm run lint`
3. `npm test`
4. `npm run build`

## Releases

Zentra releases target `abcxyzerq/Zentra` (`gh ... -R abcxyzerq/Zentra`), never `origin` (`LuxAlgo/Vela`).
