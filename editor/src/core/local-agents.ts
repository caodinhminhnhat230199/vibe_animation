/** The agent CLIs on this computer, as the local gateway reports them, and the jobs that set them up. */

export type LocalProvider = 'claude' | 'codex' | 'gemini';
export type LocalJobKind = 'install' | 'login';
export interface LocalJob { kind: LocalJobKind; state: 'running' | 'failed'; detail?: string }
export interface LocalAgentState { provider: LocalProvider; installed: boolean; version?: string; loggedIn: boolean; job?: LocalJob }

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

function validState(value: unknown): value is LocalAgentState {
  if (!object(value) || !LOCAL_PROVIDERS.includes(value.provider as LocalProvider)
    || typeof value.installed !== 'boolean' || typeof value.loggedIn !== 'boolean'
    || (value.version !== undefined && typeof value.version !== 'string')) return false;
  const { job } = value;
  return job === undefined || (object(job) && (job.kind === 'install' || job.kind === 'login')
    && (job.state === 'running' || job.state === 'failed') && (job.detail === undefined || typeof job.detail === 'string'));
}

/** The CLIs' state, or null when no gateway answers (it is not installed or not running). */
export async function fetchLocalAgents(gatewayUrl: string, fetcher: typeof fetch = fetch, signal?: AbortSignal):
  Promise<LocalAgentState[] | null> {
  let response: Response;
  try {
    response = await fetcher(`${gatewayUrl}/v1/agent/local`, { signal });
  } catch {
    return null;
  }
  if (!response.ok) return null;
  const body: unknown = await response.json().catch(() => null);
  const agents = object(body) ? body.agents : undefined;
  return Array.isArray(agents) && agents.every(validState) ? agents : null;
}

/** Asks the gateway to install a CLI or start its sign-in; false when it refused. */
export async function startLocalAgentJob(gatewayUrl: string, provider: LocalProvider, kind: LocalJobKind,
  fetcher: typeof fetch = fetch): Promise<boolean> {
  try {
    const response = await fetcher(`${gatewayUrl}/v1/agent/local/${kind}`, {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ provider }),
    });
    return response.ok;
  } catch {
    return false;
  }
}

/** The one command a new user pastes into Terminal: it installs the gateway as a login item. */
export function installCommand(origin: string): string {
  return `curl -fsSL ${origin}/install.sh | VBIE_EDITOR=${origin} sh`;
}
