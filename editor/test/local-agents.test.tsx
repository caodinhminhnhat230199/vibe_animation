// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { runAgent } from '../src/core/agent-client';
import { fetchLocalAgents, installCommand, loadLocalModels, saveLocalModel, startLocalAgentJob, type LocalAgentState } from '../src/core/local-agents';
import { LocalAgentsCard } from '../src/panels/LocalAgentsCard';

const runId = 'cc6e610f-f0a0-470f-9d90-89c7f2135f41';
const gateway = 'http://127.0.0.1:8787';
const ndjson = (...events: object[]) => new Response(events.map((event) => `${JSON.stringify(event)}\n`).join(''));
const agents = (list: LocalAgentState[]) => Response.json({ agents: list });

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('local agents', () => {
  it('reads the gateway report and treats a missing or odd gateway as not connected', async () => {
    const claude: LocalAgentState = { provider: 'claude', installed: true, version: '2.1.346 (Claude Code)', loggedIn: true };
    const all: LocalAgentState[] = [claude, { provider: 'codex', installed: false, loggedIn: false }, { provider: 'gemini', installed: false, loggedIn: false }];
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(agents(all)))).toEqual(all);
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(agents([claude])))).toBeNull();
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(agents([{ ...claude, version: 'x'.repeat(301) }, ...all.slice(1)])))).toBeNull();
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockRejectedValue(new TypeError('Failed to fetch')))).toBeNull();
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(agents([{ ...claude, provider: 'grok' as 'claude' }])))).toBeNull();
    expect(await fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(new Response('', { status: 404 })))).toBeNull();
  });

  it('keeps the model picked per account, and refuses odd model lists', async () => {
    localStorage.clear();
    expect(loadLocalModels()).toEqual({});
    let choice = saveLocalModel({}, 'claude', { model: 'opus', effort: 'high' });
    choice = saveLocalModel(choice, 'codex', { model: 'gpt-6-astra' });
    choice = saveLocalModel(choice, 'codex', {});
    expect(choice).toEqual({ claude: { model: 'opus', effort: 'high' } });
    expect(loadLocalModels()).toEqual({ claude: { model: 'opus', effort: 'high' } });
    localStorage.setItem('vbie.ai.local-models', JSON.stringify({
      claude: { model: '--evil', effort: 'max; rm' }, gemini: { model: 'gemini-helium', effort: 'low' }, codex: 'gpt-5.6-sol', grok: { model: 'x' } }));
    expect(loadLocalModels()).toEqual({ gemini: { model: 'gemini-helium', effort: 'low' } });

    const signedIn = (models: unknown) => [{ provider: 'claude', installed: true, loggedIn: true, models },
      { provider: 'codex', installed: false, loggedIn: false }, { provider: 'gemini', installed: false, loggedIn: false }];
    const read = (models: unknown) => fetchLocalAgents(gateway, vi.fn<typeof fetch>().mockResolvedValue(Response.json({ agents: signedIn(models) })));
    expect((await read([{ id: 'opus', label: 'Opus' }]))?.[0]?.models).toEqual([{ id: 'opus', label: 'Opus' }]);
    expect(await read([{ id: '-m', label: 'Bad' }])).toBeNull();
    expect(await read([{ id: 'opus', label: 'Opus', efforts: ['low', 'High!'] }])).toBeNull();
    expect(await read(Array.from({ length: 51 }, (_, i) => ({ id: `m${i}`, label: 'M' })))).toBeNull();
  });

  it('asks the gateway to install or sign in, and builds the one Terminal command', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(new Response(null, { status: 202 }))
      .mockResolvedValueOnce(new Response(null, { status: 409 }));
    expect(await startLocalAgentJob(gateway, 'codex', 'install', fetcher)).toBe(true);
    expect(await startLocalAgentJob(gateway, 'codex', 'login', fetcher)).toBe(false);
    expect(fetcher.mock.calls[0]?.[0]).toBe(`${gateway}/v1/agent/local/install`);
    expect(fetcher.mock.calls[0]?.[1]).toMatchObject({ method: 'POST', body: '{"provider":"codex"}' });
    expect(installCommand('https://vbie.example.com'))
      .toBe('curl -fsSL https://vbie.example.com/install.sh | VBIE_EDITOR=https://vbie.example.com sh');
    expect(installCommand('http://localhost:5173')).toBe('curl -fsSL http://localhost:5173/install.sh | VBIE_EDITOR=http://localhost:5173 sh');
    expect(installCommand('http://vbie.example.com')).toBeNull(); // the installer refuses plain http
    expect(installCommand('https://vbie.example.com', true))
      .toBe("$env:VBIE_EDITOR='https://vbie.example.com'; irm https://vbie.example.com/install.ps1 | iex");
    expect(installCommand('http://vbie.example.com', true)).toBeNull();
  });

  it('runs an agent app on this computer with no key, and accepts an answer without edits', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(ndjson(
      { type: 'plan', runId, text: 'Claude plan for: Hi' },
      { type: 'delta', runId, channel: 'assistant', text: 'Which button do you mean?' },
      { type: 'done', runId, steps: 0 },
    ));
    const onDelta = vi.fn();
    expect(await runAgent({ url: gateway, prompt: 'Hi', tools: ['create_shape'], signal: new AbortController().signal, fetcher,
      execute: vi.fn(), onDelta, deepseek: { local: 'claude', model: '', apiKey: '', references: [], history: [{ role: 'user', text: 'Earlier' }] } }))
      .toEqual({ stepLimitReached: false });
    expect(fetcher.mock.calls[0]?.[0]).toBe(`${gateway}/v1/agent/byok`);
    expect(JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body))).toEqual({ provider: 'claude', prompt: 'Hi', allowedTools: ['create_shape'],
      model: '', references: [], history: [{ role: 'user', text: 'Earlier' }] });
    expect(onDelta).toHaveBeenCalledWith('assistant', 'Which button do you mean?');
  });

  it('explains a missing agent app with the gateway detail', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(ndjson(
      { type: 'plan', runId, text: 'ChatGPT plan' }, { type: 'error', runId, code: 'cliMissing', detail: 'codex' }));
    await expect(runAgent({ url: gateway, prompt: 'Hi', tools: [], signal: new AbortController().signal, fetcher, execute: vi.fn(),
      deepseek: { local: 'codex', model: '', apiKey: '', references: [] } }))
      .rejects.toThrow('The agent app is not installed on this computer. Install it in AI Settings. codex');
  });
});

describe('LocalAgentsCard', () => {
  it('shows the Terminal command until the gateway answers, then the agents with their next step', async () => {
    vi.useFakeTimers();
    const onUse = vi.fn();
    const fetcher = vi.fn<typeof fetch>().mockRejectedValueOnce(new TypeError('Failed to fetch')).mockImplementation(async () => agents([
      { provider: 'claude', installed: true, version: '2.1.346 (Claude Code)', loggedIn: true },
      { provider: 'codex', installed: true, loggedIn: false, job: { kind: 'login', state: 'failed', detail: 'Login timed out' } },
      { provider: 'gemini', installed: false, loggedIn: false },
    ]));
    render(<LocalAgentsCard id="t" gatewayUrl={gateway} model="mock" disabled={false} onUse={onUse} fetcher={fetcher} />);
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(screen.getByText(`curl -fsSL ${window.location.origin}/install.sh | VBIE_EDITOR=${window.location.origin} sh`)).toBeDefined();
    expect(screen.getByText('Waiting for the helper on this computer…')).toBeDefined();

    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
    expect(screen.getByText('Signed in · 2.1.346 (Claude Code)')).toBeDefined();
    expect(screen.getByRole('alert').textContent).toBe('Sign-in failed: Login timed out');
    fireEvent.click(screen.getByRole('button', { name: 'Use Claude' }));
    expect(onUse).toHaveBeenCalledWith('claude');

    fetcher.mockResolvedValueOnce(new Response(null, { status: 202 }));
    fireEvent.click(screen.getByRole('button', { name: 'Install Antigravity' }));
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(fetcher).toHaveBeenCalledWith(`${gateway}/v1/agent/local/install`, expect.objectContaining({ body: '{"provider":"gemini"}' }));
    expect(screen.getByRole('button', { name: 'Sign in' })).toBeDefined();

    fetcher.mockResolvedValueOnce(new Response(null, { status: 202 }));
    fireEvent.click(screen.getAllByRole('button', { name: 'Update' })[1]!);
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(fetcher).toHaveBeenCalledWith(`${gateway}/v1/agent/local/update`, expect.objectContaining({ body: '{"provider":"codex"}' }));
  });

  it('shows the PowerShell command on Windows', async () => {
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143.0.0.0 Safari/537.36');
    const fetcher = vi.fn<typeof fetch>().mockRejectedValue(new TypeError('Failed to fetch'));
    render(<LocalAgentsCard id="t" gatewayUrl={gateway} model="mock" disabled={false} onUse={vi.fn()} fetcher={fetcher} />);
    expect(await screen.findByText('Open PowerShell from the Start menu.')).toBeDefined();
    expect(screen.getByText(`$env:VBIE_EDITOR='${window.location.origin}'; irm ${window.location.origin}/install.ps1 | iex`)).toBeDefined();
    expect(screen.queryByText(/Mac/)).toBeNull();
  });

  it('marks the agent in use and keeps polling while a job runs', async () => {
    const others: LocalAgentState[] = [{ provider: 'codex', installed: false, loggedIn: false }, { provider: 'gemini', installed: false, loggedIn: false }];
    vi.useFakeTimers();
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(agents([{ provider: 'claude', installed: false, loggedIn: false, job: { kind: 'install', state: 'running' } }, ...others]))
      .mockImplementation(async () => agents([{ provider: 'claude', installed: true, loggedIn: true }, ...others]));
    render(<LocalAgentsCard id="t" gatewayUrl={gateway} model="claude" disabled={false} onUse={vi.fn()} fetcher={fetcher} />);
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(screen.getByText('Installing Claude Code…')).toBeDefined();
    expect((screen.getByRole('button', { name: 'Install Claude Code' }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
    expect(screen.getByText('In use')).toBeDefined();
    await act(async () => { await vi.advanceTimersByTimeAsync(9000); });
    expect(fetcher).toHaveBeenCalledTimes(2); // nothing left to wait for
  });
});
