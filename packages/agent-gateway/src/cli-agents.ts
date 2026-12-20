/**
 * How each local agent CLI is started and read. Claude Code and Codex print JSON lines; Antigravity (the
 * Gemini CLI for personal Google accounts) speaks the Agent Client Protocol on stdio. Each gets only this
 * run's MCP server and an empty working folder.
 */
import { spawn as nodeSpawn, type ChildProcess, type SpawnOptions } from 'node:child_process';
import { createInterface } from 'node:readline';
import type { CliAgent, CliLaunch } from './cli-planner.js';
import { ProviderError } from './providers.js';

export type CliProvider = 'claude' | 'codex' | 'gemini';
export type Spawner = (command: string, args: readonly string[], options: SpawnOptions) => ChildProcess;

const STDERR_TAIL = 4096;
/** Seconds Codex waits for one tool call: the browser may take a while to render. */
const TOOL_TIMEOUT_S = 600;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function line(text: string): string {
  return [...text].map((c) => (c < ' ' || c === '\x7f' ? ' ' : c)).join('').replace(/ +/g, ' ').trim().slice(0, 300);
}

/** The JSON in a message, or the text itself (Codex nests provider errors as JSON strings). */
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
    const stop = () => child.kill('SIGTERM');
    launch.signal.addEventListener('abort', stop, { once: true });
    child.stderr?.on('data', (chunk: Buffer) => { stderr = (stderr + chunk.toString('utf8')).slice(-STDERR_TAIL); });
    child.stdin?.on('error', () => {});
    createInterface({ input: child.stdout! }).on('line', (raw) => {
      let value: unknown;
      try { value = JSON.parse(raw); } catch { return; }
      try { onLine(value); } catch (error) { failure ??= error instanceof Error ? error : new Error('cliFailed'); }
    });
    child.on('error', (error: NodeJS.ErrnoException) => {
      failure ??= error.code === 'ENOENT' ? new ProviderError('cliMissing', command) : new ProviderError('cliFailed', line(error.message));
    });
    child.on('close', (code) => {
      launch.signal.removeEventListener('abort', stop);
      if (failure) return reject(failure);
      if (launch.signal.aborted || finished) return resolve();
      if (code !== 0) return reject(new ProviderError('cliFailed', line(stderr.split('\n').filter(Boolean).at(-1) ?? `exit ${code}`)));
      resolve();
    });
    onStart({
      child,
      fail: (error) => { failure ??= error; child.kill('SIGTERM'); },
      finish: () => { finished = true; child.kill('SIGTERM'); },
    });
  });
}

function claude(spawner: Spawner): CliAgent {
  return {
    label: 'Claude',
    run: (launch) => runProcess('claude', [
      '-p', '--output-format', 'stream-json', '--verbose', '--include-partial-messages',
      '--tools', '', '--strict-mcp-config', '--setting-sources', '', '--no-session-persistence',
      '--mcp-config', JSON.stringify({ mcpServers: { vbie: { type: 'http', url: launch.mcpUrl } } }),
      '--allowedTools', 'mcp__vbie', '--system-prompt', launch.instructions,
      ...(launch.model ? ['--model', launch.model] : []),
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
      if (value.type === 'result' && (value.is_error === true || value.subtype !== 'success')) {
        throw new ProviderError('cliFailed', line(message(value.result) || String(value.subtype)));
      }
    }),
  };
}

function codex(spawner: Spawner): CliAgent {
  return {
    label: 'ChatGPT',
    run: (launch) => runProcess('codex', [
      'exec', '--json', '--ephemeral', '--skip-git-repo-check', '--ignore-user-config', '--ignore-rules',
      '-s', 'read-only', '-C', launch.cwd,
      '-c', 'approval_policy="never"',
      '-c', `mcp_servers.vbie.url=${JSON.stringify(launch.mcpUrl)}`,
      '-c', 'mcp_servers.vbie.default_tools_approval_mode="approve"',
      '-c', `mcp_servers.vbie.tool_timeout_sec=${TOOL_TIMEOUT_S}`,
      ...(launch.model ? ['-m', launch.model] : []),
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
      } else if (value.type === 'turn.failed' || value.type === 'error') {
        throw new ProviderError('cliFailed', line(message(object(value.error) ? value.error.message : value.message)));
      }
    }),
  };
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
        if (launch.model) await request('session/set_model', { sessionId, modelId: launch.model });
        const done = await request('session/prompt', { sessionId,
          prompt: [{ type: 'text', text: `${launch.instructions}\n\n---\n\n${launch.prompt}` }] });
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
          const ours = /\bvbie\b/.test(JSON.stringify(value.params.toolCall ?? ''));
          const choice = options.find((option) => String(option.kind).startsWith(ours ? 'allow_once' : 'reject_once'))
            ?? options.find((option) => String(option.kind).startsWith(ours ? 'allow' : 'reject'));
          send({ id: value.id, result: { outcome: choice ? { outcome: 'selected', optionId: choice.optionId } : { outcome: 'cancelled' } } });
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

export function cliAgent(provider: CliProvider, spawner: Spawner = nodeSpawn): CliAgent {
  return provider === 'claude' ? claude(spawner) : provider === 'codex' ? codex(spawner) : antigravity(spawner);
}
