# Agent gateway

The gateway proposes tools over HTTP. The browser runs them through the Rust editor in a draft transaction. The gateway keeps a bounded run history and never opens or edits the document itself.

```sh
pnpm --filter @vbie/agent-gateway build
pnpm --filter @vbie/agent-gateway start
```

The server listens on `127.0.0.1:8787`. Set `VBIE_AI_PORT` to change the port and `VBIE_AI_ORIGIN` to allow a different editor origin. The default origin is `http://localhost:5173`.
Send POST bodies with `Content-Type: application/json`. Browser POSTs require the configured origin. Local command line clients can omit `Origin`.

## Try it from the editor

Leave the gateway running and start the editor in another terminal:

```sh
pnpm --filter @vbie/editor dev --port 5173
```

Open `http://localhost:5173`, select **AI Agent**, and enter `Create a pulsing circle`. Generate a draft and review its preview and changes. **Accept** makes one undo step. **Reject** restores the document.

The editor uses `mock` through the local gateway without an API key. Set `VITE_VBIE_AGENT_URL` when starting the editor if the gateway address differs from `http://127.0.0.1:8787`. If the editor address differs from `http://localhost:5173`, set `VBIE_AI_ORIGIN` to that address when starting the gateway.

## Offline planner

Use `provider: "mock"` for local runs without a key. Example prompts:

- `Animate a bouncing ball`, `Make a spinning star`, `Create a pulsing circle`, `Slide in a card`, `Fade a rectangle`
- `Create a Vietnamese text banner "Chào buổi sáng"`
- `Create a button with a state machine`
- `Animate an IK pendulum swing` or `Make a pendulum loop`
- `Animate a loading circle that turns into a success checkmark`
- `Rename the selected layer to "Loading icon"` with one layer selected

The offline planner matches supported phrases to fixed recipes. Text uses the repository's bundled Roboto font. The button recipe creates Idle and Pressed states that respond to a pointer. The rig recipes build visible bone hierarchies and animate them. The planner checks tool results before reporting completion.

## HTTP and live providers

- `GET /health` returns `{ "ok": true }`.
- `GET /v1/agent/status` returns `{ "ok": true, "deepseekEnabled": boolean, "serverLiveEnabled": boolean }` for local gateway health & BYOK readiness checks.
- `POST /v1/agent/run` accepts `provider`, `prompt`, and optional `allowedTools`. It streams `plan`, `tool_call`, and `tool_result` events as newline delimited JSON, followed by `done` or `error`.
- For every `tool_call`, post `{ callId, result }` to `/v1/agent/runs/:id/results`. Use the IDs from the stream. JSON results use `{ kind: "json", value }` and image results use `{ kind: "png", base64 }`.

Live models are reached with the user's own settings from the editor: `POST /v1/agent/deepseek` for DeepSeek, and
`POST /v1/agent/byok` with `provider: "deepseek"` or `provider: "9router"`. 9Router is a local router that exposes many
models through one OpenAI-compatible API (`http://localhost:20128/v1` by default, `/chat/completions`); the run names
the router's model ID (for example `cc/claude-sonnet-4-5`), and a key is needed only when the router requires one.
`POST /v1/agent/9router/models` with optional `baseUrl` and `apiKey` returns `{ models }` from the router's `/models`
for the editor's model picker.

Live models receive the prompt and bounded tool result summaries, plus PNG draft previews for visual review unless
review is off. The gateway sends six previews per run by default and keeps the latest two in context. Set
`VBIE_AI_DRAFT_REVIEW_LIMIT` to change the per-run limit (1–12). Local gateway logs record run ID, provider, outcome, step count, and duration. The default gateway permits 60 run attempts per minute, eight active runs, and eight concurrent result uploads per process. Each pending tool call accepts one upload at a time.
## First-draft evaluation

From the repository root, build the editor WASM and run the fixed offline benchmark:

```sh
scripts/build-editor-wasm.sh
pnpm --filter @vbie/agent-gateway eval
```

The command prints the output directory for `eval.json` and `eval.md`. Set
`VBIE_EVAL_OUTPUT` to an absolute path to choose the directory. The benchmark
scores the planner's first attempt at each prompt with independent Rust WASM
validation, document queries, sampled renders and draw-list metrics. The
missing-selection case has its own score. See the [offline baseline](../../docs/progress/p6-eval/eval.md).

To run a live model, opt in on the evaluation command. DeepSeek takes `DEEPSEEK_API_KEY` and `VBIE_DEEPSEEK_MODEL`;
9Router takes `VBIE_9ROUTER_MODEL` and, when needed, `NINEROUTER_API_KEY` and `VBIE_9ROUTER_BASE_URL`:

```sh
VBIE_AI_LIVE_ENABLED=1 VBIE_EVAL_PROVIDER=9router VBIE_9ROUTER_MODEL=cc/claude-sonnet-4-5 \
  VBIE_EVAL_OUTPUT=/tmp/vbie-live-eval pnpm --filter @vbie/agent-gateway eval
```

The offline target applies to the bundled recipes. A live run writes the scores
for the selected provider and model.

## Try DeepSeek from the editor

Start both the local loopback gateway and the web editor together with one command from the repository root (builds gateway and missing WASM automatically):

```sh
pnpm dev:ai
```

Or run them separately in two terminals (`pnpm --filter @vbie/agent-gateway build && pnpm --filter @vbie/agent-gateway start` and `pnpm --filter @vbie/editor dev --port 5173`). User-supplied DeepSeek API keys work from the configured loopback editor origin by default; set `VBIE_AI_LIVE_ENABLED=0` to disable live model calls.

Open `http://localhost:5173`, switch to **AI Agent**, or click **AI Settings** (in the toolbar or **Settings** in the AI panel) to paste and save your own DeepSeek API key, choose **DeepSeek Flash** (images/video + visual render review) or **DeepSeek V4 Pro** (text prompts), configure reasoning effort (`none`/`low`/`high`/`max`), toggle visual render review, or change/test your local gateway URL (`http://127.0.0.1:8787`). Saving a key in Settings automatically switches from **Offline demo** to **DeepSeek Flash**. You can also clear or remove the saved key at any time; the browser stores it in `localStorage` in plaintext, so use a private browser profile on a shared machine.

Use **Attach** to choose one image and one video, or paste an image or video
(along with your prompt) directly into the **AI Agent** panel. Attaching media
selects Flash automatically, and pasting only fills the composer so you can
review your prompt and attachments before clicking **Generate & apply**. With
**Auto-apply result with references** enabled (the default), clicking
**Generate & apply** runs DeepSeek and applies the validated result as a single
Undo step; uncheck it if you prefer to review with Accept or Reject first. Each file can be up to 50 MiB.
Still images can be up to 128 megapixels and 32,768 pixels per side. Videos can be
up to 16 megapixels, 8192 pixels per side and five minutes long. The browser
makes up to four timestamped JPEG thumbnails from the video and resizes the
image. A visual reference is context for editable animation, and is not
embedded in the exported file. The Offline demo does not require a key.

The editor also sends attached references through BYOK for vision-capable OpenAI,
Anthropic, Gemini and OpenAI-compatible Responses models. Choose a model that
accepts image input. DeepSeek V4 Pro supports text prompts. For DeepSeek with
references, choose Flash.

DeepSeek Flash can compare up to six PNG previews of the current draft per run by default with
your references and adjust the draft before validation (configurable per request
via **Visual render review** in **AI Settings**). For an editable vector
illustration, ask the agent to import SVG with a named group for each moving
part. You can pick DeepSeek reasoning effort (`Off`, `Low`, `High`, `Max`)
directly in **AI Settings** (or set `VBIE_DEEPSEEK_REASONING_EFFORT` as a gateway
fallback).

Remember to run `pnpm --filter @vbie/agent-gateway build` before `start` after
updating the gateway package so `node dist/server.js` runs the latest build.

If Vite uses another loopback origin, set `VBIE_AI_ORIGIN` on the gateway to
match it exactly. The DeepSeek credential route accepts requests only from the
configured loopback editor origin.
