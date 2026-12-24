import { useEffect, useState } from 'react';
import type { AgentModel } from '../core/agent-reference';
import {
  fetchLocalAgents, installCommand, LOCAL_AGENTS, onWindows, startLocalAgentJob,
  type LocalAgentState, type LocalJobKind, type LocalProvider,
} from '../core/local-agents';

const JOB_NAMES: Record<LocalJobKind, string> = { install: 'Install', login: 'Sign-in', update: 'Update' };
/** How often the card asks the gateway again while something is being set up. */
const POLL_MS = 3000;

/**
 * The AI Settings card for the agent apps on this computer (Claude Code, Codex, Antigravity): connect the
 * local gateway once, then install, sign in and pick one with buttons.
 */
export function LocalAgentsCard({ id, gatewayUrl, model, disabled, onUse, fetcher = fetch }: {
  id: string;
  gatewayUrl: string;
  model: AgentModel;
  disabled: boolean;
  onUse: (provider: LocalProvider) => void;
  fetcher?: typeof fetch;
}) {
  /** Undefined until the first answer; null when no gateway answers. */
  const [agents, setAgents] = useState<LocalAgentState[] | null | undefined>(undefined);
  const [refresh, setRefresh] = useState(0);
  const [copied, setCopied] = useState(false);
  const [notice, setNotice] = useState('');
  const waiting = agents === null || agents?.some(({ job }) => job?.state === 'running');

  useEffect(() => {
    const controller = new AbortController();
    void fetchLocalAgents(gatewayUrl, fetcher, controller.signal).then((next) => {
      if (!controller.signal.aborted) setAgents(next);
    });
    return () => controller.abort();
  }, [gatewayUrl, fetcher, refresh]);

  useEffect(() => {
    if (!waiting) return;
    const timer = setTimeout(() => setRefresh((value) => value + 1), POLL_MS);
    return () => clearTimeout(timer);
  }, [waiting, agents]);

  async function start(provider: LocalProvider, kind: LocalJobKind) {
    setNotice('');
    if (!await startLocalAgentJob(gatewayUrl, provider, kind, fetcher)) {
      setNotice('The gateway could not start that. Try again.');
    }
    setRefresh((value) => value + 1);
  }

  const origin = window.location.origin;
  const windows = onWindows();
  const command = installCommand(origin, windows);
  const ready = agents?.some(({ loggedIn }) => loggedIn) ?? false;
  return (
    <section className="ai-settings-card" aria-labelledby={`${id}-local-heading`}>
      <div className="ai-settings-card-head">
        <h3 id={`${id}-local-heading`}>Your Claude, ChatGPT or Gemini account</h3>
        <span className="ai-settings-badge" data-ok={ready}>{ready ? 'Ready' : agents ? 'Sign in needed' : 'Not connected'}</span>
      </div>
      <p className="ai-settings-help">
        Uses the agent app you are signed in to on this computer, with your own plan. No API key.
      </p>
      {agents === undefined && <p className="ai-settings-help" role="status">Checking this computer…</p>}
      {agents === null && <div className="ai-local-connect">
        <ol>
          <li>{windows ? 'Open PowerShell from the Start menu.' : 'Open the Terminal app.'}</li>
          {command ? <li>
            {windows ? 'Paste this command and press Enter. It installs a small helper that starts with Windows.'
              : 'Paste this command and press Return. It installs a small helper that starts with your Mac.'}
            <div className="ai-settings-input-row">
              <code className="ai-local-command">{command}</code>
              <button type="button" onClick={() => {
                void navigator.clipboard?.writeText(command).then(() => setCopied(true), () => setCopied(false));
              }}>{copied ? 'Copied' : 'Copy'}</button>
            </div>
          </li> : <li>Open this editor over https to get the install command.</li>}
          <li>If the browser asks to allow access to devices on your local network, choose Allow.</li>
        </ol>
        <p className="ai-settings-help" role="status">Waiting for the helper on this computer…</p>
        {/^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(origin)
          && <p className="ai-settings-help">Developing locally? Run <code>pnpm dev:ai</code> instead.</p>}
      </div>}
      {agents && <ul className="ai-local-list">
        {agents.map((agent) => {
          const { label, cli, account } = LOCAL_AGENTS[agent.provider];
          const running = agent.job?.state === 'running' ? agent.job.kind : undefined;
          const status = running === 'install' ? `Installing ${cli}…`
            : running === 'update' ? `Updating ${cli}…`
            : running === 'login' ? 'Finish signing in in your browser…'
              : !agent.installed ? `${cli} is not installed`
                : !agent.loggedIn ? `Sign in with your ${account}`
                  : `Signed in · ${agent.version ?? cli}`;
          return <li key={agent.provider} className="ai-local-row">
            <div>
              <strong>{label}</strong>
              <span className="ai-settings-help">{status}</span>
              {agent.job?.state === 'failed' && <span className="ai-settings-help" role="alert">
                {JOB_NAMES[agent.job.kind]} failed: {agent.job.detail}
              </span>}
            </div>
            <div className="ai-local-actions">
            {agent.installed && <button type="button" className="ai-settings-link" disabled={disabled || Boolean(running)}
              title={`Updates ${cli}; newer versions can offer newer models`}
              onClick={() => void start(agent.provider, 'update')}>Update</button>}
            {!agent.installed ? <button type="button" disabled={disabled || Boolean(running)}
              title={`Runs the official ${cli} installer on this computer`}
              onClick={() => void start(agent.provider, 'install')}>Install {cli}</button>
              : !agent.loggedIn ? <button type="button" disabled={disabled || Boolean(running)}
                onClick={() => void start(agent.provider, 'login')}>Sign in</button>
                : model === agent.provider ? <span className="ai-settings-badge" data-ok="true">In use</span>
                  : <button type="button" className="ai-settings-primary" disabled={disabled}
                    onClick={() => onUse(agent.provider)}>Use {label}</button>}
            </div>
          </li>;
        })}
      </ul>}
      {notice && <p className="ai-settings-notice" role="alert">{notice}</p>}
    </section>
  );
}
