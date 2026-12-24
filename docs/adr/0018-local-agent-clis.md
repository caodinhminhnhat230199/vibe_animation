# ADR-0018: Local agent CLIs as AI Agent providers

Status: Accepted (2026-12-20)

## Context

Team members already have Claude Pro (and some ChatGPT or Google) plans, but no API keys. 9Router, a local
router in front of those plans, was too hard to configure for other members and was removed. A hosted website
cannot use a member's Claude or ChatGPT sign-in itself. Anthropic does not let third-party products offer
claude.ai sign-in. "Sign in with ChatGPT" is only for Codex. Each plan's own agent CLI can use its sign-in on the member's computer:

| Account | CLI | Headless interface used |
|---|---|---|
| Claude | Claude Code (`claude`) | `claude -p --output-format stream-json`, MCP via `--mcp-config` |
| ChatGPT | Codex (`codex`) | `codex exec --json`, MCP via `-c mcp_servers.vbie.*` |
| Gemini (Google account) | Antigravity (`agy`) | `agy acp` (Agent Client Protocol on stdio), MCP per session |

The Gemini CLI no longer serves personal Google accounts ("migrate to Antigravity"). `agy -p` has no
per-run MCP flag, so Antigravity is driven over ACP, where `session/new` takes the MCP servers.

## Decision

**The gateway runs the member's CLI as the planner.** `CliPlanner` implements the existing pull-based
`Planner` interface, so the run loop, policy checks, step limit and browser execution are unchanged:

- For each run the gateway creates an MCP endpoint `POST /mcp/<token>`. The token is 24 random bytes in hex,
  the server binds 127.0.0.1 only, and the endpoint is removed when the run ends. `src/mcp.ts` answers
  `initialize`, `tools/list` and `tools/call` with JSON responses (no SSE); `GET` gets 405.
- The CLI's `tools/call` is queued. `next()` returns it as the proposal, and the next `next()` answers the MCP
  call with the browser result or the gateway's policy error (`isError: true`). Parallel calls queue up.
  `close()` kills the CLI, answers pending calls with an error and removes the temp folder.
- The tools are the run's allowed core tools (with DeepSeek's schema filter). `get_reference` serves the
  attached reference images from the gateway, and the prompt names them. Render results go back as images,
  at most 12 per run, with the strip motion note.
- Instructions are DeepSeek's planner instructions plus the render-review rules: Claude gets them as
  `--system-prompt-file` in the run folder, and Codex and Antigravity get them ahead of the prompt. The CLI's default model is used
  unless the request names one.

**Lockdown of the CLI's own tools.** The CLI starts in an empty temp folder.
- Claude: `--tools ""` (no built-in tools), `--strict-mcp-config`, `--setting-sources ""` (no user hooks,
  plugins or CLAUDE.md), `--allowedTools mcp__vbie`.
- Codex: `--disable shell_tool --disable unified_exec` (no shell at all), `-s read-only`, `--ignore-user-config`,
  `--ignore-rules`, `--ephemeral`, `approval_policy="never"` and `default_tools_approval_mode="approve"` for the
  vbie server only.
- Antigravity: the gateway answers every ACP permission request. A request is allowed only when it is
  Antigravity's structured `call_mcp_tool` call targeting server `vbie` and an allowed tool name (`kind` absent,
  `other`, or `execute`, with `args` and `rawInput` agreeing when both are present), or a generic ACP request
  whose `kind` is absent or `other` and whose title is exactly one of the run's tool names, optionally after a
  `vbie` server prefix. Searching the serialized request for "vbie" was rejected in review: the run folder
  (`vbie-agent-*`) or any model-written text would match. Requests the client does not serve (`fs/*`,
  `terminal/*`) get JSON-RPC `-32601` so the session does not stall. The prompt, references and history are all
  model input, so no CLI gets a shell or file tools.

The MCP URL, with its token, is on the Claude and Codex command lines and so is visible to other local users
in `ps`. This is accepted: the gateway is per user, on a single-user computer.

**Process limits.** A CLI still running 5 s after SIGTERM gets SIGKILL. The run folder is removed only after the CLI
exits. A stdout event line over 8 MiB, finished or not, fails the run.

**Requests.** `POST /v1/agent/byok` accepts `provider: "claude" | "codex" | "gemini"` with no key, an optional
model (`[A-Za-z0-9._:/[\]-]{0,128}`), references and history. Failures map to `cliMissing`, `cliFailed` (with
the CLI's own words as `detail`) and `cliMcpFailed`. A live run may finish with zero steps, for example a
question or a quota notice; the editor then shows the model's words.

**Setup from the editor.**
- `GET /v1/agent/local` reports, per CLI, whether it is installed (its version), whether it is signed in, and
  any running or failed job. It needs the editor's `Origin`, so a page without CORS cannot probe or flood it.
  One check, up to six short processes, runs at a time and is reused for 2 s.
  For a signed-in CLI it also lists `models`, each with the reasoning `efforts` it takes:
  - Claude Code lists none, so the gateway carries the Claude app's list (2026-12-24) by full model ID. Each
    one was checked through Claude Code on the owner's Pro account. Opus and Sonnet 5.6, Fable 5.2 and Haiku 5.5
    come first; older versions go under "More models". Fable needs usage credits on Pro and is tagged so. All take
    `--effort`, and so does the default model.
  - Codex's come from `codex debug models`, listed ones first, then the ones it hides from its own picker, which
    ChatGPT accounts can still use. Its own reviewer, `codex-auto-review`, is left out. Their efforts come from
    `supported_reasoning_levels`.
  - Antigravity's `agy models` names one model per effort (`gemini-4-neon-high`). They are grouped back into one
    model, and the effort goes back on the name at `session/set_model`.
  Model lists are reused for 10 minutes and dropped after a job. The composer's model menu shows one row per
  signed-in account, plus DeepSeek, which runs on a key. Hovering or clicking a row shows its models, and the picked
  model's efforts show below them. The model and effort picked for each account are kept in the browser and sent as
  the run's `model` and `effort`: Claude `--effort`, Codex `model_reasoning_effort`, Antigravity the model name.
- `POST /v1/agent/local/install|login` starts one of a fixed set of commands, accepted only with the editor's
  `Origin`:
  - the official install scripts (`claude.ai/install.sh`, `antigravity.google/cli/install.sh`);
  - Codex through npm or Homebrew;
  - `claude auth login`, `codex login` and `agy login`.
- The request picks a provider and never names a command. There is one job per provider.
- `POST /v1/agent/local/update` updates a CLI with its own updater: `claude update`, `agy update`, and for Codex
  `brew upgrade --cask codex` when Homebrew installed it, else npm. This matters for models: OpenAI refused every
  newer ChatGPT model to Codex 0.154 (`model_not_in_accessible_catalog`). After the update to 0.179,
  `codex debug models` listed them and each one ran.
- These routes also need `VBIE_AI_ORIGIN` to be set explicitly. The default origin, `http://localhost:5173`, is any
  Vite dev server's.

**Hosted editor.**
- `install/install.sh`, served next to the editor, installs the gateway for one macOS user. It requires an
  `https` editor origin (or loopback for development); the editor shows the command only for such an origin:
  - Node 20+, or the official Node build in `~/.vbie/node`;
  - the gateway in `~/.vbie/gateway`;
  - a launchd item `vn.vbie.agent-gateway` with `VBIE_AI_ORIGIN=<editor origin>` and a PATH that finds the
    CLIs.
- `scripts/package-agent-gateway.sh <dist>` writes `install.sh` and `agent-gateway.tgz` into the deployed editor.
- `VBIE_AI_ORIGIN` takes a comma-separated list. Live runs require an origin from that list, which replaces the
  old localhost-only check.
- The gateway answers Chrome's private-network preflight.

## Consequences

- Members use their own plan and quota; nothing is billed per token, and nothing needs an API key.
- Each member installs once (one Terminal command), then installs, signs in to and picks the CLI with buttons.
  The setup covers macOS and Windows (below), not Linux. A page on `https` reaching `http://127.0.0.1` works in Chrome and Edge with
  the local-network prompt; Safari is untested.
- This is for internal use: each member uses their own account on their own computer. The editor must not be
  offered to outside users this way.
- CLI output formats can change between versions; the drivers read only a few fields and fail with the CLI's
  own words.
- Claude Code, Codex and Antigravity report the run's token use (Claude's from its `result` event, with cache
  reads and writes counted as input; Codex's from `turn.completed`; Antigravity's from `session/prompt`, with
  `cachedReadTokens` and `cachedWriteTokens` counted as input and `thoughtTokens` counted as output). Not done:
  DeepSeek's `plan_draft` checklist for CLI runs. Antigravity's live MCP tool-call path has been verified on
  `agy` 1.6.1.

## Windows (2026-12-25)

The editor shows a PowerShell command instead of the Terminal one when the browser runs on Windows.

- **Installer.** `install/install.ps1` does what `install.sh` does, for one user and without administrator rights: Node
  20+ or the official build in `~\.vbie\node`, the gateway in `~\.vbie\gateway`, and a start at sign-in. The same script
  uninstalls when `VBIE_UNINSTALL` is `1`. It stops when another gateway holds the port.
  It runs in Windows PowerShell 5.1 and PowerShell 7.
- **Start at sign-in** is an `HKCU` Run entry that runs `~\.vbie\start.ps1` hidden. The script starts the gateway again
  when it ends, which launchd does on macOS. A scheduled task was rejected: a sign-in trigger can need an administrator.
- **Starting a CLI** (`src/command.ts`). npm installs a CLI as a `.cmd` file. Node refuses to start one without
  `cmd.exe`, and `cmd.exe` would read quotes and `%` in arguments as its own syntax. The gateway finds the program behind
  the file and starts that, so no argument passes through a shell. App aliases in `WindowsApps` are passed over: the
  Claude Desktop app registers one named `claude`.
- **Stopping a CLI** uses `taskkill /T`, because Windows has no signals and a CLI may have started processes of its own.
- **Instructions go in a file** on every OS: a Windows command line holds 32,767 characters.
- **Installing the CLIs** uses each vendor's PowerShell installer. Codex is updated by its installer too.
- The `windows` CI job installs, restarts and uninstalls the gateway on a real Windows, and installs all three CLIs through
  it. It has no accounts, so signing in and a full run on Windows need a person.

## Prompt enhancement (2026-12-21)

The composer's Enhance button turns a draft prompt into a complete brief, which the user reviews before sending.
Undo brings the draft back until the prompt is sent.
- The rewrite runs on the model the user picked, through `POST /v1/agent/enhance`, for the editor origin only:
  - a local CLI gets an MCP server with no tools, an empty run folder, and `ENHANCE_INSTRUCTIONS` as its
    instructions;
  - DeepSeek gets one Responses call without tools.
- The editor sends the artboard size, the top layer names, the attachments and the scoped selection as context.
- The instructions ask for goal, elements, motion, states, references, quality and done-when checks, in the
  request's language. They also say to keep every explicit requirement, read unaccented Vietnamese by meaning,
  and never invent an artboard size.
- At most two rewrites run at once, each within 3 minutes. The offline demo has no rewrite.

