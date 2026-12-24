/** The agent CLIs on this computer, as the local gateway reports them, and the jobs that set them up. */

export type LocalProvider = 'claude' | 'codex' | 'gemini';
export type LocalJobKind = 'install' | 'login' | 'update';
export interface LocalJob { kind: LocalJobKind; state: 'running' | 'failed'; detail?: string }
/** A model and the reasoning efforts it takes (none listed: the CLI decides). */
export interface LocalModel { id: string; label: string; efforts?: string[]; defaultEffort?: string; older?: boolean; note?: string }
export interface LocalAgentState {
  provider: LocalProvider; installed: boolean; version?: string; loggedIn: boolean; models?: LocalModel[];
  /** The efforts the CLI's default model takes. */
  defaultEfforts?: string[];
  job?: LocalJob;
}
/** The model and effort picked per account; missing means the CLI's own default. */
export interface LocalPick { model?: string; effort?: string }
export type LocalModelChoice = Partial<Record<LocalProvider, LocalPick>>;

export const LOCAL_PROVIDERS: readonly LocalProvider[] = ['claude', 'codex', 'gemini'];
/** The account each provider signs in with, and the CLI that does the work. */
export const LOCAL_AGENTS: Record<LocalProvider, { label: string; cli: string; account: string }> = {
  claude: { label: 'Claude', cli: 'Claude Code', account: 'Claude Pro, Max, Team or Enterprise' },
  codex: { label: 'ChatGPT', cli: 'Codex', account: 'ChatGPT Plus, Pro, Business or Enterprise' },
  gemini: { label: 'Gemini', cli: 'Antigravity', account: 'Google account' },
};

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const short = (value: unknown) => value === undefined || (typeof value === 'string' && value.length <= 300);
const MODEL_ID = /^[A-Za-z0-9][A-Za-z0-9._:/[\]-]{0,127}$/;
const EFFORT = /^[a-z]{1,12}$/;
const effortOk = (value: unknown) => typeof value === 'string' && EFFORT.test(value);
const effortsOk = (value: unknown) => value === undefined || (Array.isArray(value) && value.length <= 8 && value.every(effortOk));
const validModels = (value: unknown) => value === undefined || (Array.isArray(value) && value.length <= 50
  && value.every((model) => object(model) && typeof model.id === 'string' && MODEL_ID.test(model.id)
    && typeof model.label === 'string' && model.label.length <= 80
    && effortsOk(model.efforts) && (model.defaultEffort === undefined || effortOk(model.defaultEffort))
    && (model.older === undefined || typeof model.older === 'boolean') && short(model.note)));

function validState(value: unknown, index: number): value is LocalAgentState {
  if (!object(value) || value.provider !== LOCAL_PROVIDERS[index]
    || typeof value.installed !== 'boolean' || typeof value.loggedIn !== 'boolean' || !short(value.version)
    || !validModels(value.models) || !effortsOk(value.defaultEfforts)) return false;
  const { job } = value;
  return job === undefined || (object(job) && (job.kind === 'install' || job.kind === 'login' || job.kind === 'update')
    && (job.state === 'running' || job.state === 'failed') && short(job.detail));
}

/** The CLIs' state, or null when no gateway answers (it is not installed or not running). */
export async function fetchLocalAgents(gatewayUrl: string, fetcher: typeof fetch = fetch, signal?: AbortSignal):
  Promise<LocalAgentState[] | null> {
  let response: Response;
  try {
    response = await fetcher(`${gatewayUrl}/v1/agent/local`, { signal, redirect: 'error' });
  } catch {
    return null;
  }
  if (!response.ok) return null;
  const body: unknown = await response.json().catch(() => null);
  const agents = object(body) ? body.agents : undefined;
  return Array.isArray(agents) && agents.length === LOCAL_PROVIDERS.length && agents.every(validState) ? agents : null;
}

/** Asks the gateway to install a CLI or start its sign-in; false when it refused. */
export async function startLocalAgentJob(gatewayUrl: string, provider: LocalProvider, kind: LocalJobKind,
  fetcher: typeof fetch = fetch): Promise<boolean> {
  try {
    const response = await fetcher(`${gatewayUrl}/v1/agent/local/${kind}`, {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ provider }), redirect: 'error',
    });
    return response.ok;
  } catch {
    return false;
  }
}

export function onWindows(): boolean {
  return /Windows NT/.test(navigator.userAgent);
}

/**
 * The one command a new user pastes into Terminal, or PowerShell on Windows: it installs the gateway and starts it
 * at every sign-in. Null for an editor served over plain http from another host, which the installer refuses.
 */
export function installCommand(origin: string, windows = onWindows()): string | null {
  if (!/^(https:\/\/[A-Za-z0-9.-]+|http:\/\/(localhost|127\.0\.0\.1))(:\d+)?$/.test(origin)) return null;
  if (windows) return `$env:VBIE_EDITOR='${origin}'; irm ${origin}/install.ps1 | iex`;
  return `curl -fsSL ${origin}/install.sh | VBIE_EDITOR=${origin} sh`;
}

const MODEL_CHOICE_STORAGE = 'vbie.ai.local-models';

export function loadLocalModels(): LocalModelChoice {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(MODEL_CHOICE_STORAGE) ?? '{}');
    if (!object(saved)) return {};
    return Object.fromEntries(LOCAL_PROVIDERS.flatMap((provider) => {
      const entry = saved[provider];
      const pick: LocalPick = {};
      if (object(entry) && typeof entry.model === 'string' && MODEL_ID.test(entry.model)) pick.model = entry.model;
      if (object(entry) && effortOk(entry.effort)) pick.effort = entry.effort as string;
      return pick.model || pick.effort ? [[provider, pick]] : [];
    }));
  } catch {
    return {};
  }
}

/** Saves the model and effort picked for one account; an empty pick goes back to the CLI's defaults. */
export function saveLocalModel(choice: LocalModelChoice, provider: LocalProvider, pick: LocalPick): LocalModelChoice {
  const next = { ...choice };
  const kept: LocalPick = { ...(pick.model ? { model: pick.model } : {}), ...(pick.effort ? { effort: pick.effort } : {}) };
  if (kept.model || kept.effort) next[provider] = kept;
  else delete next[provider];
  try { localStorage.setItem(MODEL_CHOICE_STORAGE, JSON.stringify(next)); } catch { /* kept for this session only */ }
  return next;
}
