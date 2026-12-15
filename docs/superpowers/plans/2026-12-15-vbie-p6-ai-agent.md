# Phase 6 — AI Agent in the Editor Implementation Plan

> **For agents:** Work one task at a time on `feat/p6-ai-agent`. Use TDD, keep files <= ~400 lines, zero `unwrap()`/`expect()` outside tests, maintain `vbie-editor-core` line coverage >= 90%, update `docs/progress/2026-12-15-p6-progress.html` after each task, and obtain an independent review (`Approved`) before moving to the next task. Live provider and hosting choices remain with the owner.

**Spec:** `docs/superpowers/specs/2026-12-15-vbie-p6-design.md`

---

### Task 1 — Branch Setup, P6 Progress Page, Core AI Queries & `render_strip` (`P6a-1`)
- Extend `core/crates/vbie-editor-core/src/summary.rs` to include `"stateMachines"` and `"events"` only when non-empty.
- Add `core/crates/vbie-editor-core/src/inspect_ai.rs` + wire into `query.rs` (`Query::QueryNodes`, `Query::Validate`, `Query::PerfReport`).
- Add `render::strip` in `core/crates/vbie-editor-core/src/render.rs` and `Editor::render_strip` in `editor.rs` (side-by-side PNG strip, bounded by `4096 × 4096` pixels and `MAX_SIDE = 8192`, preview state untouched).
- Add tests in `core/crates/vbie-editor-core/tests/ai.rs`.
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 2 — Unified Rust Tool Layer (`vbie-editor-core::tools`) + WASM/TS Bridge (`P6a-2`)
- Add `core/crates/vbie-editor-core/src/tools/{mod,schema,dispatch,edit}.rs` exposing all 17 Read/See/Edit/Check tools (`tool_definitions()`, `call_tool()`).
- Wire `tool_definitions`, `WasmEditor::render_strip`, and `WasmEditor::call_tool` into `core/crates/vbie-editor-wasm/src/lib.rs`, rebuild WASM via `./scripts/build-editor-wasm.sh`.
- Add TS types & `EditorCore` methods (`toolDefinitions`, `callTool`, `renderStrip`, `validate`, `perfReport`, `queryNodes`) in `editor/src/core/{types,editor-core}.ts`.
- Add `core/crates/vbie-editor-core/tests/ai_tools.rs` and `editor/test/ai-tools.test.ts`.
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 3 — `@vbie/agent-gateway` HTTP Service & Multi-Provider Adapter (`P6b`)
- Update `pnpm-workspace.yaml` with `packages/*` and add `packages/agent-gateway` (`@vbie/agent-gateway`).
- Implement HTTP server (`GET /health`, `POST /v1/agent/run` streaming NDJSON proposals, `POST /v1/agent/runs/:id/results` for client-executed tool results), bounded short-lived run state, server-side env key config, step cap & tool permission policy, provider adapters (Anthropic, OpenAI, Gemini, plus deterministic offline `BuiltInPlanner` `mock` provider). The gateway must never hold or mutate the editor document.
- Update `eslint.config.js` / root `tsconfig` / `scripts/check-all.sh` (or workspace `test`/`lint`/`tsc`) so `@vbie/agent-gateway` participates cleanly in repo gates.
- Add comprehensive Vitest tests for HTTP routing, provider payload normalization, permission blocking, and `BuiltInPlanner` end-to-end tool loop.
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 4 — `@vbie/editor` AI Chat Panel (`AgentPanel`) with Draft Transactions (`P6c`)
- Implement `editor/src/panels/AgentPanel.tsx` + `editor/src/core/agent-client.ts` (consuming gateway proposals, executing them in the browser draft transaction, posting each result back; use the local built-in planner when offline), styled in `editor/src/app/theme.css`.
- Add right-panel tab switcher (`Inspector | AI`) in `App.tsx`, disabled cleanly (`inert`) in Preview mode, wrapping agent runs in `core.begin()` -> live tool execution + frame strip preview + change list -> `Accept` (`core.commit()` one undo step) / `Reject` (`core.rollback()`), cancelling open drafts on document replace or mode conflict.
- Add RTL/Vitest tests (`editor/test/agent-panel.test.tsx`) testing full Accept -> single Undo/Redo and Reject -> zero document mutation.
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 5 — MCP Server (`vbie mcp` in `vbie-cli`) (`P6d`)
- Add `core/crates/vbie-cli/src/mcp.rs` implementing MCP JSON-RPC 2.0 over stdio (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`), backed directly by `vbie_editor_core::tools`, supporting `--file <path>` and `--save` / `save_document` / `open_document` session control cleanly (`#![forbid(unsafe_code)]`, zero `.unwrap()`).
- Wire `vbie mcp [--file <path>]` in `core/crates/vbie-cli/src/main.rs`.
- Add integration tests spawning/driving `mcp` handler against stdio/buffers (`initialize`, `tools/list` 17+ tools, `tools/call` shape + keyframes + `render_frame` image content block + error handling).
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 6 — AI Evaluation Harness (`P6e`)
- Add evaluation benchmark suite (e.g., `packages/agent-gateway/eval/suite.json` + `eval.mjs` + Vitest test) running 16 diverse designer prompts end-to-end against real `EditorCore` WASM + `BuiltInPlanner` (and supporting live provider via CLI flag/env), measuring pass rate (`validate`, structural invariants, `render_strip` non-blank & frame delta checks, `perf_report`).
- Verify `> 50%` criterion (target `16/16` offline planner pass rate, zero invalid docs) and emit JSON/Markdown report.
- Verify `./scripts/check-all.sh` green, commit, independent review `Approved`, update `p6-progress.html`.

### Task 7 — Walkthrough, `ADR-0009`, Results HTML, Docs & Local Merge
- Headless Chrome CDP walkthrough authoring an animation via `AgentPanel` (showing preview strip, Accept -> single Undo, exported `.vbie` validated via `vbie-cli`), capturing `docs/progress/img/p6-editor-agent.png` and `docs/progress/img/p6-agent-preview.png`.
- Write `docs/adr/0009-ai-agent.md`, `docs/progress/2026-12-15-p6-results.html`, finalize `docs/progress/2026-12-15-p6-progress.html`, update `AGENTS.md`, `core/AGENTS.md`, `editor/AGENTS.md`, `docs/ROADMAP.md`, `docs/HANDOFF.md`, `docs/BACKLOG.md`, archive `docs/process/ledgers/2026-12-15-vbie-p6-ai-agent.md`.
- Full `./scripts/check-all.sh` green, independent review `Approved`, local fast-forward merge into `main` (NEVER push).
