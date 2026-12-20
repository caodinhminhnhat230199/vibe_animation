/**
 * Install and sign-in state of the local agent CLIs, and the fixed commands that install them or start
 * their sign-in. Nothing here runs a command the request names: the editor only picks a provider.
 */
import { execFile } from 'node:child_process';
import type { CliProvider } from './cli-agents.js';

export const CLI_PROVIDERS: readonly CliProvider[] = ['claude', 'codex', 'gemini'];
/** `output` is stdout and stderr together, for messages; `stdout` alone, for parsing. */
export interface CommandResult { code: number; output: string; stdout?: string }
export type Runner = (command: string, args: readonly string[], timeoutMs: number) => Promise<CommandResult>;
export type JobKind = 'install' | 'login';
export interface Job { kind: JobKind; state: 'running' | 'failed'; detail?: string }
/** A model and the reasoning efforts it takes; the CLI picks the effort when none is given. */
export interface AgentModel { id: string; label: string; efforts?: string[]; defaultEffort?: string }
export interface AgentState {
  provider: CliProvider; installed: boolean; version?: string; loggedIn: boolean;
  /** The models the signed-in account offers; the CLI's default is used when none is picked. */
  models?: AgentModel[];
  job?: Job;
}

const CHECK_MS = 15_000;
/** Checks start up to six processes: one check at a time, reused this long. */
const CACHE_MS = 2000;
/** Model lists change rarely and take a network call: reused this long, and dropped after a job. */
const MODELS_MS = 10 * 60_000;
const MAX_MODELS = 50;
const MODEL_ID = /^[A-Za-z0-9][A-Za-z0-9._:/[\]-]{0,127}$/;
export const EFFORT = /^[a-z]{1,12}$/;
/** Claude Code lists no models: these are its aliases for the newest model of each family, and its `--effort` levels. */
const CLAUDE_EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'];
const CLAUDE_MODELS: AgentModel[] = [['fable', 'Fable'], ['opus', 'Opus'], ['sonnet', 'Sonnet'], ['haiku', 'Haiku']]
  .map(([id, label]) => ({ id: id!, label: label!, efforts: CLAUDE_EFFORTS }));
/** Antigravity names one model per effort (`gemini-4-neon-high`): they are grouped back into one model. */
const AGY_EFFORT = /^(.+)-(low|medium|high|xhigh|max)$/;
const JOB_MS: Record<JobKind, number> = { install: 10 * 60_000, login: 5 * 60_000 };
const COMMANDS: Record<CliProvider, string> = { claude: 'claude', codex: 'codex', gemini: 'agy' };
const INSTALLERS: Partial<Record<CliProvider, string>> = {
  claude: 'curl -fsSL https://claude.ai/install.sh | bash',
  gemini: 'curl -fsSL https://antigravity.google/cli/install.sh | bash',
};

export const runCommand: Runner = (command, args, timeoutMs) => new Promise((resolve) => {
  execFile(command, args, { timeout: timeoutMs, maxBuffer: 1024 * 1024, env: process.env }, (error, stdout, stderr) => {
    const code = error ? (typeof error.code === 'number' ? error.code : -1) : 0;
    resolve({ code, output: `${stdout}\n${stderr}`, stdout });
  });
});

function lastLine(output: string): string {
  return output.split('\n').map((line) => line.trim()).filter(Boolean).at(-1)?.slice(0, 300) ?? '';
}

async function signedIn(provider: CliProvider, run: Runner): Promise<boolean> {
  if (provider === 'claude') {
    const { code, output } = await run('claude', ['auth', 'status'], CHECK_MS);
    return code === 0 && /"loggedIn"\s*:\s*true/.test(output);
  }
  if (provider === 'codex') {
    const { code, output } = await run('codex', ['login', 'status'], CHECK_MS);
    return code === 0 && /logged in/i.test(output) && !/not logged in/i.test(output);
  }
  return (await run('agy', ['login', '--status'], CHECK_MS)).code === 0;
}

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * The models a CLI offers. Codex's come from `codex debug models`: the listed ones first, then the ones it hides
 * from its own picker, which ChatGPT accounts can still use. Antigravity's come from `agy models` lines.
 */
async function listModels(provider: CliProvider, run: Runner): Promise<AgentModel[]> {
  if (provider === 'claude') return CLAUDE_MODELS;
  const result = await run(COMMANDS[provider], provider === 'codex' ? ['debug', 'models'] : ['models'], CHECK_MS);
  if (result.code !== 0) return [];
  const output = result.stdout ?? result.output;
  let found: AgentModel[] = [];
  if (provider === 'codex') {
    let parsed: unknown;
    try { parsed = JSON.parse(output); } catch { return []; }
    const models = object(parsed) && Array.isArray(parsed.models) ? parsed.models : [];
    // codex-auto-review is Codex's own reviewer, not a model to plan with.
    found = models.filter(object).filter((model) => model.slug !== 'codex-auto-review').sort((a, b) => Number(b.visibility === 'list') - Number(a.visibility === 'list'))
      .flatMap((model) => {
        if (typeof model.slug !== 'string') return [];
        const levels = Array.isArray(model.supported_reasoning_levels) ? model.supported_reasoning_levels : [];
        const efforts = levels.flatMap((level: unknown) => (object(level) && typeof level.effort === 'string' ? [level.effort] : []));
        return [{ id: model.slug, label: typeof model.display_name === 'string' ? model.display_name : model.slug,
          ...(efforts.length ? { efforts } : {}),
          ...(typeof model.default_reasoning_level === 'string' ? { defaultEffort: model.default_reasoning_level } : {}) }];
      });
  } else {
    const grouped = new Map<string, AgentModel>();
    for (const line of output.split('\n')) {
      const [id = '', name = ''] = line.split('\t').map((part) => part.trim());
      if (!id || !name) continue;
      const [, base = id, effort] = id.match(AGY_EFFORT) ?? [];
      const model = grouped.get(base) ?? { id: base, label: effort ? name.replace(/\s*\([^)]*\)$/, '') : name, efforts: [] };
      if (effort) model.efforts!.push(effort);
      grouped.set(base, model);
    }
    found = [...grouped.values()].map(({ efforts, ...model }) => (efforts?.length ? { ...model, efforts } : model));
  }
  return found.filter(({ id }) => MODEL_ID.test(id)).slice(0, MAX_MODELS).map(({ label, efforts, defaultEffort, ...model }) => ({
    ...model, label: label.slice(0, 80) || model.id,
    ...(efforts ? { efforts: efforts.filter((effort) => EFFORT.test(effort)).slice(0, 8) } : {}),
    ...(defaultEffort && EFFORT.test(defaultEffort) ? { defaultEffort } : {}),
  }));
}

/** Tracks the install and sign-in jobs (one per provider) and reports each CLI's state. */
export class AgentSetup {
  private readonly jobs = new Map<CliProvider, Job>();
  private checking?: Promise<AgentState[]>;
  private checked?: { at: number; agents: AgentState[] };
  private readonly models = new Map<CliProvider, { at: number; models: AgentModel[] }>();

  constructor(private readonly run: Runner = runCommand) {}

  async state(): Promise<AgentState[]> {
    if (!this.checked || Date.now() - this.checked.at >= CACHE_MS) {
      this.checking ??= this.check().finally(() => { this.checking = undefined; });
      this.checked = { at: Date.now(), agents: await this.checking };
    }
    return this.checked.agents.map((agent) => {
      const job = this.jobs.get(agent.provider);
      return job ? { ...agent, job } : agent;
    });
  }

  private check(): Promise<AgentState[]> {
    return Promise.all(CLI_PROVIDERS.map(async (provider) => {
      const version = await this.run(COMMANDS[provider], ['--version'], CHECK_MS);
      const installed = version.code === 0;
      const loggedIn = installed && await signedIn(provider, this.run);
      const models = loggedIn ? await this.modelsOf(provider) : [];
      return {
        provider, installed,
        ...(installed ? { version: lastLine(version.output) } : {}),
        loggedIn,
        ...(models.length ? { models } : {}),
      };
    }));
  }

  private async modelsOf(provider: CliProvider): Promise<AgentModel[]> {
    const cached = this.models.get(provider);
    if (cached && Date.now() - cached.at < MODELS_MS) return cached.models;
    const models = await listModels(provider, this.run);
    if (models.length) this.models.set(provider, { at: Date.now(), models });
    return models;
  }

  /** Starts installing or signing in; false while another job for this provider runs. */
  start(provider: CliProvider, kind: JobKind): boolean {
    if (this.jobs.get(provider)?.state === 'running') return false;
    const job: Job = { kind, state: 'running' };
    this.jobs.set(provider, job);
    void this.command(provider, kind).then(({ code, output }) => {
      this.checked = undefined; // the CLI's state changed
      this.models.delete(provider);
      if (this.jobs.get(provider) !== job) return;
      if (code === 0) this.jobs.delete(provider);
      else this.jobs.set(provider, { kind, state: 'failed', detail: lastLine(output) || `exit ${code}` });
    });
    return true;
  }

  private async command(provider: CliProvider, kind: JobKind): Promise<CommandResult> {
    if (kind === 'login') {
      return provider === 'claude' ? this.run('claude', ['auth', 'login'], JOB_MS.login)
        : this.run(COMMANDS[provider], ['login'], JOB_MS.login);
    }
    const script = INSTALLERS[provider];
    if (script) return this.run('/bin/bash', ['-c', script], JOB_MS.install);
    // Codex has no install script: npm when Node is here, else Homebrew.
    if ((await this.run('npm', ['--version'], CHECK_MS)).code === 0) {
      return this.run('npm', ['install', '-g', '@openai/codex'], JOB_MS.install);
    }
    if ((await this.run('brew', ['--version'], CHECK_MS)).code === 0) {
      return this.run('brew', ['install', '--cask', 'codex'], JOB_MS.install);
    }
    return { code: 1, output: 'Install Node.js or Homebrew first, then try again.' };
  }
}
