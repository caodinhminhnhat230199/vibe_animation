/**
 * How each local agent CLI is started and read. Claude Code and Codex print JSON lines; Antigravity (the
 * Gemini CLI for personal Google accounts) speaks the Agent Client Protocol on stdio. Each gets only this
 * run's MCP server and an empty working folder.
 */
import type { ChildProcess } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import type { CliAgent, CliLaunch } from './cli-planner.js';
import { spawnCommand, stopCommand, type Spawner } from './command.js';
import { ProviderError } from './providers.js';

export type CliProvider = 'claude' | 'codex' | 'gemini';
export type { Spawner };

const STDERR_TAIL = 4096;
/** One stdout line (a JSON event) longer than this fails the run instead of filling memory. */
const MAX_LINE = 8 * 1024 * 1024;
/** A CLI still running this long after SIGTERM gets SIGKILL. */
const KILL_AFTER_MS = 5000;
/** Seconds Codex waits for one tool call: the browser may take a while to render. */
const TOOL_TIMEOUT_S = 600;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function line(text: string): string {
  return [...text].map((c) => (c < ' ' || c === '\x7f' ? ' ' : c)).join('').replace(/ +/g, ' ').trim().slice(0, 300);
}

/** The JSON in a message, or the text itself (Codex nests provider errors as JSON strings). */
/** A token count from a CLI's usage report; anything else counts as 0. */
function tokens(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? Math.floor(value) : 0;
}

function message(value: unknown): string {
  if (typeof value !== 'string') return object(value) ? message(value.message) : '';
  try {
    const parsed: unknown = JSON.parse(value);
    if (object(parsed)) return message(object(parsed.error) ? parsed.error.message : parsed.message) || value;
  } catch { /* plain text */ }
  return value;
}

interface Control { child: ChildProcess; fail: (error: Error) => void; finish: () => void }

/**
 * Spawns the CLI and calls `onLine` per stdout line until it exits; fails with `cliMissing` or `cliFailed`.
 * `finish` ends a CLI that keeps running after its work is done.
 */
function runProcess(command: string, args: readonly string[], launch: CliLaunch, spawner: Spawner,
  onStart: (control: Control) => void, onLine: (value: unknown) => void): Promise<void> {
  return new Promise((resolve, reject) => {
    let child: ChildProcess;
    try {
      child = spawner(command, args, { cwd: launch.cwd, stdio: ['pipe', 'pipe', 'pipe'], env: process.env });
    } catch {
      return reject(new ProviderError('cliMissing', command));
    }
    let stderr = '';
    let failure: Error | undefined;
    let finished = false;
    let closed = false;
    let killer: NodeJS.Timeout | undefined;
    const stop = () => {
      if (closed || killer) return;
      stopCommand(child, 'SIGTERM');
      killer = setTimeout(() => { if (!closed) stopCommand(child, 'SIGKILL'); }, KILL_AFTER_MS);
    };
    const fail = (error: Error) => {
      failure ??= error;
      stop();
    };
    launch.signal.addEventListener('abort', stop, { once: true });
    child.stderr?.on('data', (chunk: Buffer) => { stderr = (stderr + chunk.toString('utf8')).slice(-STDERR_TAIL); });
    child.stdin?.on('error', () => {});
    const oversized = () => fail(new ProviderError('cliFailed', 'The agent app printed an oversized event.'));
    let open = 0; // bytes since the last newline: a line that never ends must not fill memory either
    child.stdout?.on('data', (chunk: Buffer) => {
      const end = chunk.lastIndexOf(10);
      open = end < 0 ? open + chunk.length : chunk.length - end - 1;
      if (open > MAX_LINE) oversized();
    });
    createInterface({ input: child.stdout! }).on('line', (raw) => {
      if (raw.length > MAX_LINE) return oversized();
      let value: unknown;
      try { value = JSON.parse(raw); } catch { return; }
      try { onLine(value); } catch (error) { fail(error instanceof Error ? error : new Error('cliFailed')); }
    });
    child.on('error', (error: NodeJS.ErrnoException) => {
      failure ??= error.code === 'ENOENT' ? new ProviderError('cliMissing', command) : new ProviderError('cliFailed', line(error.message));
    });
    child.on('close', (code) => {
      closed = true;
      clearTimeout(killer);
      launch.signal.removeEventListener('abort', stop);
      if (failure) return reject(failure);
      if (launch.signal.aborted || finished) return resolve();
      if (code !== 0) return reject(new ProviderError('cliFailed', line(stderr.split('\n').filter(Boolean).at(-1) ?? `exit ${code}`)));
      resolve();
    });
    onStart({
      child,
      fail,
      finish: () => { finished = true; stop(); },
    });
  });
}

function claude(spawner: Spawner): CliAgent {
  return {
    label: 'Claude',
    run: async (launch) => {
      // Too long for a Windows command line (32,767 characters) together with everything else on it.
      const instructions = join(launch.cwd, 'instructions.md');
      writeFileSync(instructions, launch.instructions);
      return runProcess('claude', [
        '-p', '--output-format', 'stream-json', '--verbose', '--include-partial-messages',
        '--tools', '', '--strict-mcp-config', '--setting-sources', '', '--no-session-persistence',
        '--mcp-config', JSON.stringify({ mcpServers: { vbie: { type: 'http', url: launch.mcpUrl } } }),
        '--allowedTools', 'mcp__vbie', '--system-prompt-file', instructions,
        ...(launch.model ? ['--model', launch.model] : []),
        ...(launch.effort ? ['--effort', launch.effort] : []),
      ], launch, spawner, ({ child }) => child.stdin?.end(launch.prompt), (value) => {
        if (!object(value)) return;
        if (value.type === 'system' && value.subtype === 'init' && Array.isArray(value.mcp_servers)) {
          const vbie = value.mcp_servers.find((server) => object(server) && server.name === 'vbie');
          if (!object(vbie) || vbie.status !== 'connected') throw new ProviderError('cliMcpFailed');
        }
        if (value.type === 'stream_event' && object(value.event) && value.event.type === 'content_block_delta'
          && object(value.event.delta)) {
          const { delta } = value.event;
          if (delta.type === 'text_delta' && typeof delta.text === 'string') launch.onDelta({ channel: 'assistant', text: delta.text });
          else if (delta.type === 'thinking_delta' && typeof delta.thinking === 'string') launch.onDelta({ channel: 'reasoning', text: delta.thinking });
          else launch.onDelta({ channel: 'assistant', text: '' }); // progress only: tool arguments are not shown
        }
        if (value.type === 'result' && object(value.usage)) {
          // input_tokens counts only the uncached part; the cache reads and writes are input too.
          const { usage } = value;
          const cached = tokens(usage.cache_read_input_tokens);
          launch.onUsage({ inputTokens: tokens(usage.input_tokens) + cached + tokens(usage.cache_creation_input_tokens),
            outputTokens: tokens(usage.output_tokens), cachedTokens: cached, elapsedMs: tokens(value.duration_ms) });
        }
        if (value.type === 'result' && (value.is_error === true || value.subtype !== 'success')) {
          throw new ProviderError('cliFailed', line(message(value.result) || String(value.subtype)));
        }
      });
    },
  };
}

function codex(spawner: Spawner): CliAgent {
  return {
    label: 'ChatGPT',
    run: (launch) => runProcess('codex', [
      'exec', '--json', '--ephemeral', '--skip-git-repo-check', '--ignore-user-config', '--ignore-rules',
      '--disable', 'shell_tool', '--disable', 'unified_exec', // no shell: the vbie tools are its only tools
      '-s', 'read-only', '-C', launch.cwd,
      '-c', 'approval_policy="never"',
      '-c', `mcp_servers.vbie.url=${JSON.stringify(launch.mcpUrl)}`,
      '-c', 'mcp_servers.vbie.default_tools_approval_mode="approve"',
      '-c', `mcp_servers.vbie.tool_timeout_sec=${TOOL_TIMEOUT_S}`,
      ...(launch.model ? ['-m', launch.model] : []),
      ...(launch.effort ? ['-c', `model_reasoning_effort=${JSON.stringify(launch.effort)}`] : []),
      '-',
    ], launch, spawner, ({ child }) => child.stdin?.end(`${launch.instructions}\n\n---\n\n${launch.prompt}`), (value) => {
      if (!object(value)) return;
      const item = object(value.item) ? value.item : undefined;
      if (value.type === 'item.completed' && item?.type === 'agent_message' && typeof item.text === 'string') {
        launch.onDelta({ channel: 'assistant', text: `${item.text}\n` });
      } else if (value.type === 'item.completed' && item?.type === 'reasoning' && typeof item.text === 'string') {
        launch.onDelta({ channel: 'reasoning', text: `${item.text}\n` });
      } else if (value.type === 'item.started' || value.type === 'item.updated') {
        launch.onDelta({ channel: 'assistant', text: '' });
      } else if (value.type === 'turn.completed' && object(value.usage)) {
        const { usage } = value;
        launch.onUsage({ inputTokens: tokens(usage.input_tokens), outputTokens: tokens(usage.output_tokens),
          cachedTokens: tokens(usage.cached_input_tokens), elapsedMs: 0 });
      } else if (value.type === 'turn.failed' || value.type === 'error') {
        throw new ProviderError('cliFailed', line(message(object(value.error) ? value.error.message : value.message)));
      }
    }),
  };
}

/**
 * Whether an ACP permission request is for one of this run's MCP tools: either Antigravity's structured
 * `call_mcp_tool` targeting server `vbie` and an allowed tool name, or a generic ACP tool call with no
 * kind (or `other`) whose title is an allowed tool name (optionally after a `vbie` server prefix).
 * Anything else, such as the CLI's own file, shell or fetch tools, is refused.
 */
function runTool(toolCall: unknown, tools: readonly string[]): boolean {
  if (!object(toolCall)) return false;
  if (toolCall.name === 'call_mcp_tool') {
    if (toolCall.kind !== undefined && toolCall.kind !== 'other' && toolCall.kind !== 'execute') return false;
    const args = object(toolCall.args) ? toolCall.args : undefined;
    const raw = object(toolCall.rawInput) ? toolCall.rawInput : undefined;
    const input = args ?? raw;
    if (!input) return false;
    if (args && raw && (args.ServerName !== raw.ServerName || args.ToolName !== raw.ToolName)) return false;
    return input.ServerName === 'vbie' && typeof input.ToolName === 'string' && tools.includes(input.ToolName);
  }
  if ((toolCall.kind !== undefined && toolCall.kind !== 'other') || typeof toolCall.title !== 'string') return false;
  const name = toolCall.title.trim().replace(/^(mcp[_:]+)?vbie(__|[_:/.]|\s*[:/]\s*)/, '');
  return tools.includes(name);
}

/** Antigravity over the Agent Client Protocol: the MCP server is given per session, unlike its CLI flags. */
function antigravity(spawner: Spawner): CliAgent {
  return {
    label: 'Gemini',
    run: (launch) => {
      let child: ChildProcess | undefined;
      let next = 0;
      let sessionId = '';
      const waiting = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
      const send = (value: Record<string, unknown>) => child?.stdin?.write(`${JSON.stringify({ jsonrpc: '2.0', ...value })}\n`);
      const request = (method: string, params: Record<string, unknown>) => new Promise<unknown>((resolve, reject) => {
        const id = ++next;
        waiting.set(id, { resolve, reject });
        send({ id, method, params });
      });
      const session = async () => {
        await request('initialize', { protocolVersion: 1,
          clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false } });
        const created = await request('session/new', { cwd: launch.cwd,
          mcpServers: [{ type: 'http', name: 'vbie', url: launch.mcpUrl, headers: [] }] });
        sessionId = object(created) && typeof created.sessionId === 'string' ? created.sessionId : '';
        // Antigravity names one model per effort (setup.ts groups them): the effort goes back on the name.
        const model = launch.model && launch.effort ? `${launch.model}-${launch.effort}` : launch.model;
        if (model) await request('session/set_model', { sessionId, modelId: model });
        const done = await request('session/prompt', { sessionId,
          prompt: [{ type: 'text', text: `${launch.instructions}\n\n---\n\n${launch.prompt}` }] });
        if (object(done) && object(done.usage)) {
          const { usage } = done;
          const cached = tokens(usage.cachedReadTokens);
          launch.onUsage({
            inputTokens: tokens(usage.inputTokens) + cached + tokens(usage.cachedWriteTokens),
            outputTokens: tokens(usage.outputTokens) + tokens(usage.thoughtTokens),
            cachedTokens: cached,
            elapsedMs: 0,
          });
        }
        if (object(done) && done.stopReason === 'refusal') throw new ProviderError('cliFailed', 'The model refused the request.');
      };
      launch.signal.addEventListener('abort', () => {
        if (sessionId) send({ method: 'session/cancel', params: { sessionId } });
      }, { once: true });
      return runProcess('agy', ['acp'], launch, spawner, (control) => {
        child = control.child;
        session().then(control.finish,
          (error: unknown) => control.fail(error instanceof Error ? error : new ProviderError('cliFailed')));
      }, (value) => {
        if (!object(value)) return;
        if (typeof value.id === 'number' && waiting.has(value.id) && value.method === undefined) {
          const entry = waiting.get(value.id)!;
          waiting.delete(value.id);
          if (object(value.error)) entry.reject(new ProviderError('cliFailed', line(message(value.error.message))));
          else entry.resolve(value.result);
          return;
        }
        if (value.method === 'session/request_permission' && object(value.params)) {
          // Only this run's MCP tools may run; the CLI's own tools (files, terminal) are refused.
          const options = Array.isArray(value.params.options) ? value.params.options.filter(object) : [];
          const ours = runTool(value.params.toolCall, launch.tools);
          const choice = options.find((option) => String(option.kind).startsWith(ours ? 'allow_once' : 'reject_once'))
            ?? options.find((option) => String(option.kind).startsWith(ours ? 'allow' : 'reject'));
          send({ id: value.id, result: { outcome: choice ? { outcome: 'selected', optionId: choice.optionId } : { outcome: 'cancelled' } } });
          return;
        }
        if (typeof value.id === 'number' || typeof value.id === 'string') {
          // A request this client does not serve (files, terminal): answer it so the session does not stall.
          send({ id: value.id, error: { code: -32601, message: 'Method not found' } });
          return;
        }
        if (value.method === 'session/update' && object(value.params) && object(value.params.update)) {
          const { update } = value.params;
          const said = object(update.content) && typeof update.content.text === 'string' ? update.content.text : '';
          if (update.sessionUpdate === 'agent_message_chunk') launch.onDelta({ channel: 'assistant', text: said });
          else if (update.sessionUpdate === 'agent_thought_chunk') launch.onDelta({ channel: 'reasoning', text: said });
          else launch.onDelta({ channel: 'assistant', text: '' });
        }
      });
    },
  };
}

export function cliAgent(provider: CliProvider, spawner: Spawner = spawnCommand): CliAgent {
  return provider === 'claude' ? claude(spawner) : provider === 'codex' ? codex(spawner) : antigravity(spawner);
}
