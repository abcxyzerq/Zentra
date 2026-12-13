# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

The working method, the four-way gate, verification rules, code ground rules, changelog and
commit rules live in `AGENTS.md` and apply in full:

@AGENTS.md

## Workflow

1. Read the relevant code before editing.
2. Plan complex changes before running tools.
3. Define what done looks like before you start.
4. Keep CLAUDE.md short. Record recurring mistakes.
5. Use subagents only when they reduce main context.
6. Give yourself a concrete way to verify the result.
7. Run the checks. Fix failures before moving on.
8. Report what changed and what was actually verified.

## What this repository is

Zentra (package `zentra`) is a desktop charting and trading app for MetaTrader 5, built as a
Tauri app. It is a fork of the Vela charting library:

- `src/`, `packages/vela-ui/` — the Vela library. `AGENTS.md` describes this part.
- `desktop/` — the Zentra app (layout in `desktop/README.md`). `app.ts` and
  `popout-window.ts` only wire modules together and build charts through
  `desktop/shell/workspace.ts`, so a pop-out has every tool a tab has. Zentra runs no Pine
  scripts: every indicator is built in.
- A new right-sidebar panel follows "Side panels" in `desktop/README.md` (placement, font,
  surface, header, `hidden`); `test/desktop-panel-rules.test.ts` checks part of it.
- Zentra Journal is part of the app UI (`desktop/journal/`). `src-tauri/src/journal.rs`
  only stores its data and reads the old separate journal's `journal.db` once to migrate it.

## Commands

```sh
npm ci
npm run typecheck
npm run lint                 # eslint (boundary ACLs) + CSS lint
npm test                     # vitest run (src/**/*.test.ts, test/**/*.test.{ts,mjs})
npx vitest run test/<name>.test.ts      # one file
npx vitest run -t "<test name>"         # one test by name
npm run build                # builds @luxalgo/vela-ui, then tsup
npm run playground           # library playground, http://localhost:5190
npm run desktop:web:dev      # desktop UI in a browser, http://localhost:5191
npm run desktop              # tauri dev (needs Rust + Tauri prerequisites)
npm run desktop:package      # tauri build; output in src-tauri/target/release/bundle/
npm run i18n:extract         # after adding msg() strings
npm run new-component        # scaffold a vela-ui component
```

Dev servers for the browser preview are in `.claude/launch.json`.

## Releases

Zentra releases go to `abcxyzerq/Zentra` (always `gh ... -R abcxyzerq/Zentra`), never to
`origin` (LuxAlgo/Vela). Steps and release-note format: the `zentra-release` skill.
