# ADR-0009: AI Agent in the Editor

- Status: Accepted
- Date: 2026-12-17
- Scope: P6 shared tools, browser drafts, agent gateway, MCP host and evaluation

## Context

Designers need to draft animations from a prompt, inspect the result and continue editing by hand. External agents need the same editing operations. ADR-0006 puts document ownership, command validation and exact history in the Rust editor. P6 keeps that boundary and uses the existing file format and draw list.

## Decisions

### Share tool definitions and execution in Rust

`vbie-editor-core::tools` defines 18 Read, See, Edit and Check tools. Edit tools use the existing command bus. Read and Check use editor queries. See tools use the Rust renderer for PNG frames and strips. Validation works on a clone. Performance checks report draw-list metrics for a fresh frame. The WASM bridge returns structured JSON or PNG bytes to the browser. The CLI hosts the same tool layer for MCP. The host supplies the selection for `get_selection`.

`import_svg` adds an editable group under the active artboard and returns its ID and the import report. Named SVG groups become named layers. The tool checks inline SVG against a 64 KiB byte limit and a 1,024-node XML limit before asking the existing importer to create objects. It requires explicit geometry in place of SVG `<use>` references, which can expand recursively. The import joins the caller's transaction and MCP applies its document budget before committing.

The shared layer bounds argument size, nesting and array width before dispatch. Each host enforces its own transport budget before parsing. The gateway uses a generated tool catalog from Rust as its authority for tool names and provider schemas. `scripts/export-agent-tools.sh --check` detects catalog drift.

### Verify motion on a fresh runtime instance

`verify_motion` samples two to sixteen chosen animation times or replays the
same interactive step script as `render_state_machine`. It can return a PNG
filmstrip or a report of the mean absolute premultiplied RGBA differences
between consecutive frames. Differences use a scale of 0–1,000. The report
lists every pair strictly over the requested threshold by its zero-based frame
indices. A reported jump indicates visual change, which may be intentional.
The strip has a one-megapixel budget. Scripts establish the viewport before
dispatching the first pointer action and send all draw resources to each fresh
raster replay. Verification targets the active artboard by index and rejects
unknown or incorrectly typed scripted inputs.

### Keep the browser in charge of the draft

The AI Agent panel opens a single Rust transaction through the editor's edit path. The canvas and timeline show changes during the draft, and the panel displays rendered previews and a change list. Accept commits one undo step. Reject rolls it back. Escape, file replacement, Undo/Redo and unmount cancel the draft; switching tabs, modes or Preview does not, whether the agent is still working or done (changed 2026-12-23: a running draft used to be lost). Manual edits are locked while it is open.

The browser receives tool proposals over HTTP with NDJSON events. It executes the tools against its own WASM document and posts bounded result envelopes to the matching run and call. The gateway has no document editor or arbitrary filesystem tool.

### Plan and review live drafts

The editor opts in to a draft checklist for live providers. The gateway handles
`plan_draft` and `review_draft` as run metadata, outside the document commands
and their step budget. The plan lists parts, timeline, states, and up to 12
prompt-derived checks. The provider must record it before the gateway dispatches
an edit. After validation the provider reports each check as met, unmet, or
unverified. The editor displays the checklist in the chat turn. If the plan
still has pending, unmet, or unverified items, the editor leaves the draft open
for manual review.

### Keep provider configuration server-side

`@vbie/agent-gateway` binds to loopback by default. The editor uses the deterministic `mock` planner. Live models are DeepSeek and models behind a local 9Router, both run with the user's own settings from the editor (the earlier OpenAI, Anthropic and Gemini server-key adapters were removed on 2026-12-20). Live models receive the prompt and bounded result summaries, plus draft previews when review is on. See [ADR-0010](0010-deepseek-editor-references.md) for the preview limits and the 9Router bridge. The gateway logs run metadata.

Update (2026-12-20): 9Router is removed from the gateway and the editor. The live providers are now DeepSeek with the user's own key and the local agent CLIs (Claude Code, Codex, Antigravity), beside the offline `mock` planner; see [ADR-0018](0018-local-agent-clis.md).

The gateway caps starts at 60 per minute per process, active runs and concurrent result uploads at eight each, and proposals at 12 per run. Each result request is capped at 8 MiB, with a 32 MiB cumulative result budget per run. Render proposals have a pixel budget, including strip dividers. A live model that goes over it gets the largest size that fits and the run goes on (2026-12-25); those refusals count only against the step limit. The HTTP transport checks browser origins and bounds planner and result waits. Deployment, authentication and provider choice are separate owner decisions.

### Give MCP a bounded native editor session

`vbie mcp` uses newline-delimited JSON-RPC over stdio and supports MCP `2024-11-05` and `2025-03-26`. It exposes the same Rust tools and optional file operations. Launch-time `--file` and `--save` grant fixed paths. A save requires an explicit tool call. Errors roll back edit calls before replying. The native host checks input lines, results, document data, rendered pixels and command expansion against budgets.

### Measure the first draft with real WASM

The fixed suite evaluates the first attempt at 15 design prompts using independent validation, structural checks, rendered samples, runtime pointer inputs and draw-list metrics. The missing-selection case has a separate score. The offline baseline reached 15/15 design drafts and 1/1 missing-selection checks with zero invalid documents. This measures the built-in recipes on the fixed prompts. Live adapter tests use fake HTTP. Live scoring requires a separate opt-in run with a configured key, model and output directory.

## Consequences

- P6 introduces no file-format or draw-list version. Accepted edits export as normal `.vbie` documents.
- The editor and MCP share command validation and tool schemas. They have different session boundaries. The editor groups a full draft into one Undo step. MCP commits successful edit calls per request.
- The offline planner covers fixed recipes. The benchmark does not establish a success rate for open-ended prompts or external providers.
- Hosted access, live quality and provider data policy remain open. The browser walkthrough exercises the download export path. Native file picker interaction and multi-layer button transition blending remain outside the checked scenarios.

## Evidence

- [P6 results and Chrome walkthrough](../progress/2026-12-15-p6-results.html)
- [Offline evaluation report](../progress/p6-eval/eval.md)
- [Gateway setup](../../packages/agent-gateway/README.md)
- [MCP setup](../../core/crates/vbie-cli/README.md)
