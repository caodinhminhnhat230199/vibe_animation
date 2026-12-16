# Phase 6 — AI Agent in the Editor (`P6`) Design Spec

- **Status:** Working draft for P6a (2026-12-15); live provider and hosting remain owner decisions.
- **Branch:** `feat/p6-ai-agent` (branched from `main` at `2d54ac6`)
- **Baseline anchors:** Architecture spec `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` (§8 AI agent, §20 open questions/risks), `docs/ROADMAP.md` §6 (P6), ADR-0006 (command bus + transactions + AI foundations), ADR-0007 (state machines), ADR-0008 (text/bones/constraints).

## 1. Goals & Core Invariant

**No shortcuts:** the AI agent must mutate `.vbie` documents **only** through the validated `vbie-editor-core` command bus (`Editor::apply` + `begin` / `commit` / `rollback`), ensuring every edit is format-valid, undoable in a single user step, and rendered identically across Rust, Web, React, and Flutter.

Success criteria (from `docs/ROADMAP.md`):
- Tool layer covers Read, See, Edit, and Check operations backed by `vbie-editor-core` and shared identically by the in-editor AI chat (`vbie-editor-wasm`) and external AI agents (`vbie mcp` via `vbie-cli`).
- Provider-agnostic agent gateway (`@vbie/agent-gateway`) keeps LLM API keys server-side, rate-limits & logs runs, supports Anthropic / OpenAI / Gemini when API keys are supplied in env, and provides a deterministic local `mock` planner (`BuiltInPlanner`) for offline dev, CI, and evaluation.
- Live provider selection and deployment are reserved for the owner; P6a and offline tests do not depend on either choice.
- In-editor AI Chat panel (`AgentPanel`) executes agent work inside a draft transaction (`core.begin()` / `core.rollback()` / `core.commit()`), shows live visual preview + frame strip + diff summary, and turns **Accept** into a single atomic undo step or **Reject** into a full rollback.
- Quantitative evaluation harness (`> 50%` first-draft success rate target across diverse prompts spanning shapes, easing, loading/success icons, interactive state machines, Vietnamese text, and rigged IK).

## 2. Architecture

```
  Designer -> AgentPanel <--- proposals/results ---> @vbie/agent-gateway
                 |                                (Node; keys stay server-side)
                 v
        vbie-editor-wasm (browser draft transaction)
                 |
                 v
        vbie-editor-core::tools (shared definitions and execution)
                 ^
                 |
          Native Editor <--- `vbie mcp` <--- External MCP Client
```

### 2.1 Why a unified Rust tool layer (`vbie-editor-core::tools`)
Implementing tool schemas and tool execution once in `vbie-editor-core::tools` eliminates schema drift and behavior divergence between browser chat and external MCP agents:
- **Zero I/O inside `vbie-editor-core`:** pure computation, JSON arguments in, JSON text + PNG bytes out (`vbie-editor-core` remains WASM-clean and `#![forbid(unsafe_code)]`).
- **Two thin wrappers:** `vbie-editor-wasm` encodes PNGs to base64 JSON for the browser; `vbie-cli` adds `vbie mcp` (line-delimited JSON-RPC 2.0 over stdin/stdout, MCP protocol `2024-11-05` / `2025-03-26`).
- The gateway never owns the editor document: it streams proposed tool calls to the browser, which executes them in its draft transaction and posts results back to a bounded run-specific endpoint. The gateway then resumes the LLM loop. `get_selection` receives the browser selection as host context; an external MCP session supplies its own selection context.

## 3. Tool Surface (17 Tools)

| Category | Tools | Backing Core Primitive |
|---|---|---|
| **Read** | `get_document_summary`, `get_selection`, `query_nodes`, `get_animation`, `get_state_machines`, `get_rig` | `Query::Summary`, host selection, `Query::QueryNodes`, `Query::Animations`, `Query::StateMachines`, `Query::Rig` |
| **See** | `render_frame`, `render_strip` | `Editor::render_frame`, `Editor::render_strip` |
| **Edit** | `apply_commands`, `create_shape`, `set_property`, `add_keyframes`, `set_interpolation`, `create_state_machine`, `add_transition` | `Editor::apply` (`Create`, `AddShape`, `Set`, `SetKeyframe`, `SetInterpolation`, `AddStateMachine`/`AddLayer`/`AddState`/`AddInput`, `AddTransition`/`AddCondition`) |
| **Check** | `validate`, `perf_report` | `Query::Validate`, `Query::PerfReport` |

### 3.1 `summary`, `queryNodes`, `validate`, `perfReport`, `render_strip`
- `summary` appends `"stateMachines"` and `"events"` arrays only when non-empty (preserving `summary_is_compact` compatibility for existing non-SM files).
- `queryNodes` filters first-artboard nodes by optional `typeName` (case-insensitive) and optional `nameContains` (case-insensitive substring), returning `{ id, type, name, parentId, bounds }`.
- `validate` checks structural invariants and computes `minRuntime`, object/artboard counts, and diagnostic `issues`.
- `perfReport` emits a single posed frame draw list via a fresh `Instance` (without disturbing editor incremental preview state) and reports byte length, draw calls, paths defined/updated, masks, `saveLayer` count, `maxLayerDepth`, `clipCalls`, vertices, and performance warnings (`drawCalls > 100`, `saveLayers > 4`, `maxLayerDepth > 8`, `masks > 4`). It rejects lists larger than 16 MiB before decoding them into an additional owned command vector.
- `render_strip` renders `count` (`1..=16`) evenly spaced poses over `[from, to]` into a side-by-side PNG strip with 1px dark dividers (bounded by `4096 × 4096` total pixels and `MAX_SIDE = 8192`).

## 4. Provider Gateway & Deterministic Mock Planner

- `@vbie/agent-gateway` is a Node workspace package under `packages/agent-gateway`. The client chooses the provider in each run request. API keys (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`) and model names stay on the server. Live providers require explicit server opt-in.
- Supports HTTP `GET /health`, `POST /v1/agent/run` (`NDJSON` events: `plan` -> `tool_call` -> `tool_result` -> `done`/`error`) and `POST /v1/agent/runs/:id/results` for browser-executed tool results. Run state, request bytes, wait time, `MAX_STEPS`, and tool allow/deny lists are bounded; logs redact keys and private document content.
- Includes deterministic `BuiltInPlanner` (`provider: "mock"`) capable of turning natural language specs (bouncing balls, spinners, pulsing stars, buttons with state machines, slide-in cards, Vietnamese text banners, pendulum/IK swings, pendulum loops, layer cleanup/renaming, eased motions) into verified multi-step tool calls (`create_shape` -> `add_keyframes` -> `set_interpolation` -> `render_strip` -> `validate` -> `perf_report`) so automated tests and offline walkthroughs execute end-to-end with zero network dependency.

## 5. Editor Integration (`AgentPanel`)

- Right-side inspector tab switcher in `@vbie/editor` (`Design | AI Agent`) disabled cleanly (`inert`) during Preview mode.
- Uses existing `EditorCore.begin()` / `commit()` / `rollback()`:
  1. Starting a prompt when no draft transaction is open calls `core.begin()`, runs tools in draft state via `core.callTool(...)` with automatic viewport/timeline live preview, captures rendered frames/strips and itemized command/change log, and displays `Accept` / `Reject`.
  2. **Accept** calls `core.commit()`, sealing all AI edits into a single undoable step.
  3. **Reject** calls `core.rollback()`, discarding every draft mutation cleanly.
  4. Opening a file, undoing/redoing, closing, or entering Preview safely cancels any open AI draft (`rollback()`).

## 6. Evaluation Criteria

A dedicated offline harness runs >= 16 representative designer prompts (simple motion, easing curves, vector icons, multi-step loading/success, interactive state machines, Vietnamese `Text`, rigged `Bone`/`IKConstraint`, invalid-input edge recovery) through `@vbie/agent-gateway` + `vbie-cli` / `@vbie/editor` tool runner, scoring:
1. Tool execution succeeds without uncaught errors,
2. Document passes `validate` (`valid === true`),
3. Target structural/animation/SM invariants hold,
4. Non-trivial rendered pixels & animation deltas verified via `render_strip` / `perf_report`.
Pass threshold per spec: **> 50%** (target >= 90% on offline planner benchmark + clear live-LLM smoke support when API keys are set).
