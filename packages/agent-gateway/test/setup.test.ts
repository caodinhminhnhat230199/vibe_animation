import { describe, expect, it, vi } from 'vitest';
import { AgentSetup, type CommandResult, type Runner } from '../src/setup.js';
import { selectStrongestModel } from '../src/cli-routing.js';

const efforts = ['low', 'medium', 'high', 'xhigh', 'max'];
const claudeModel = (id: string, label: string, extra = {}) => ({ id, label, efforts, ...extra });

function runner(answers: Record<string, CommandResult | (() => Promise<CommandResult>)>) {
  const calls: string[] = [];
  const run: Runner = async (command, args) => {
    const key = [command, ...args].join(' ');
    calls.push(key);
    const answer = answers[key];
    return typeof answer === 'function' ? answer() : answer ?? { code: 127, output: 'not found' };
  };
  return { run, calls };
}

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('AgentSetup', () => {
  it('reports which CLIs are installed and signed in', async () => {
    const { run } = runner({
      'claude --version': { code: 0, output: '2.1.346 (Claude Code)\n' },
      'claude auth status': { code: 0, output: '{\n  "loggedIn": true,\n  "authMethod": "claude.ai"\n}\n' },
      'codex --version': { code: 0, output: 'codex-cli 0.154.0\n' },
      'codex login status': { code: 1, output: '\nNot logged in\n' },
    });
    const [claude, ...rest] = await new AgentSetup(run).state();
    expect(claude).toMatchObject({ provider: 'claude', installed: true, version: '2.1.346 (Claude Code)', loggedIn: true, defaultEfforts: efforts });
    expect(claude!.models!.slice(0, 5)).toEqual([claudeModel('claude-opus-5-6', 'Opus 5.6'), claudeModel('claude-sonnet-5-6', 'Sonnet 5.6'),
      claudeModel('claude-fable-5-2', 'Fable 5.2', { note: 'Requires usage credits' }), claudeModel('claude-haiku-5-5', 'Haiku 5.5'),
      claudeModel('claude-opus-5-5', 'Opus 5.5', { older: true })]);
    expect(selectStrongestModel('claude', claude!.models, '').model).toBe('claude-opus-5-6');
    expect(claude!.models).toHaveLength(17);
    expect(rest).toEqual([
      { provider: 'codex', installed: true, version: 'codex-cli 0.154.0', loggedIn: false },
      { provider: 'gemini', installed: false, loggedIn: false },
    ]);
  });

  it('runs only the fixed installer and sign-in commands, one job per provider', async () => {
    let finish: (result: CommandResult) => void = () => {};
    const { run, calls } = runner({
      '/bin/bash -c curl -fsSL https://claude.ai/install.sh | bash': () => new Promise((resolve) => { finish = resolve; }),
      'npm --version': { code: 0, output: '11.5.1' },
      'npm install -g @openai/codex': { code: 1, output: 'npm error code EACCES\nnpm error permission denied\n' },
      'agy login': { code: 0, output: 'Signed in' },
    });
    const setup = new AgentSetup(run, 'darwin');
    expect(setup.start('claude', 'install')).toBe(true);
    expect(setup.start('claude', 'login')).toBe(false);
    expect(setup.start('codex', 'install')).toBe(true);
    expect(setup.start('gemini', 'login')).toBe(true);
    await tick();
    const state = await setup.state();
    expect(state.map(({ job }) => job)).toEqual([
      { kind: 'install', state: 'running' },
      { kind: 'install', state: 'failed', detail: 'npm error permission denied' },
      undefined,
    ]);
    finish({ code: 0, output: '' });
    await tick();
    expect((await setup.state())[0]!.job).toBeUndefined();
    expect(calls.filter((call) => !call.endsWith('--version') && !call.includes('status'))).toEqual([
      '/bin/bash -c curl -fsSL https://claude.ai/install.sh | bash', 'agy login', 'npm install -g @openai/codex']);
  });

  it('updates each CLI with its own updater, and Codex through whichever installed it', async () => {
    const brew = runner({ 'brew list --cask codex': { code: 0, output: 'codex' } });
    const setup = new AgentSetup(brew.run, 'darwin');
    setup.start('claude', 'update');
    setup.start('gemini', 'update');
    setup.start('codex', 'update');
    await tick();
    await tick();
    expect(brew.calls).toEqual(['claude update', 'agy update', 'brew list --cask codex', 'brew upgrade --cask codex']);
    const npm = runner({});
    new AgentSetup(npm.run, 'darwin').start('codex', 'update');
    await tick();
    await tick();
    expect(npm.calls).toEqual(['brew list --cask codex', 'npm install -g @openai/codex@latest']);
  });

  it('installs Codex with Homebrew without Node, and says what is missing without either', async () => {
    const brew = runner({ 'brew --version': { code: 0, output: 'Homebrew 5.0.0' } });
    new AgentSetup(brew.run, 'darwin').start('codex', 'install');
    await tick();
    await tick();
    expect(brew.calls).toEqual(['npm --version', 'brew --version', 'brew install --cask codex']);

    const bare = new AgentSetup(runner({}).run, 'darwin');
    bare.start('codex', 'install');
    await tick();
    await tick();
    expect((await bare.state())[1]!.job).toEqual({ kind: 'install', state: 'failed', detail: 'Install Node.js or Homebrew first, then try again.' });
  });
  it('runs the vendors\' PowerShell installers on Windows, and updates Codex with its own', async () => {
    const { run, calls } = runner({});
    const setup = new AgentSetup(run, 'win32');
    for (const provider of ['claude', 'codex', 'gemini'] as const) setup.start(provider, 'install');
    await tick();
    const install = (url: string) => 'powershell -NoProfile -ExecutionPolicy Bypass -Command '
      + `try { irm ${url} | iex } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }`;
    expect(calls).toEqual([install('https://claude.ai/install.ps1'), install('https://chatgpt.com/codex/install.ps1'),
      install('https://antigravity.google/cli/install.ps1')]);
    calls.length = 0;
    for (const provider of ['claude', 'codex', 'gemini'] as const) setup.start(provider, 'update');
    await tick();
    expect(calls).toEqual(['claude update', install('https://chatgpt.com/codex/install.ps1'), 'agy update']);
  });
});

describe('AgentSetup models', () => {
  it('lists the models of each signed-in CLI and reuses them', async () => {
    const level = (effort: string) => ({ effort, description: '' });
    const codexModels = JSON.stringify({ models: [
      { slug: 'gpt-reserve', display_name: 'GPT-Reserve', visibility: 'hide', default_reasoning_level: 'medium', supported_reasoning_levels: [level('low'), level('medium')] },
      { slug: 'gpt-6-astra', display_name: 'GPT-6-Astra', visibility: 'list', default_reasoning_level: 'low', supported_reasoning_levels: [level('low'), level('ultra'), level('BAD!')] },
      { slug: '-x', display_name: 'Bad id', visibility: 'list' },
      { slug: 'codex-auto-review', display_name: 'Codex Auto Review', visibility: 'hide' },
    ] });
    const { run, calls } = runner({
      'claude --version': { code: 0, output: '2.1.346 (Claude Code)' },
      'claude auth status': { code: 0, output: '{ "loggedIn": true }' },
      'codex --version': { code: 0, output: 'codex-cli 0.154.0' },
      'codex login status': { code: 0, output: 'Logged in using ChatGPT' },
      'codex debug models': { code: 0, output: `${codexModels}\nWARN cache stale {x}`, stdout: codexModels },
      'agy --version': { code: 0, output: '1.6.1' },
      'agy login --status': { code: 0, output: '' },
      'agy models': { code: 0, output: 'Fetching available models...\ngemini-4-neon-high\tGemini Neon (High)\ngemini-4-neon-low\tGemini Neon (Low)\n'
        + 'gemini-helium-low\tGemini Helium (Low)\ngemini-flash\tGemini Flash\n' },
    });
    const setup = new AgentSetup(run);
    expect((await setup.state()).slice(1).map(({ models }) => models)).toEqual([
      [{ id: 'gpt-6-astra', label: 'GPT-6-Astra', efforts: ['low', 'ultra'], defaultEffort: 'low' },
        { id: 'gpt-reserve', label: 'GPT-Reserve', older: true, efforts: ['low', 'medium'], defaultEffort: 'medium' }],
      [{ id: 'gemini-4-neon', label: 'Gemini Neon', efforts: ['high', 'low'] }, { id: 'gemini-helium', label: 'Gemini Helium', efforts: ['low'] },
        { id: 'gemini-flash', label: 'Gemini Flash' }],
    ]);
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(Date.now() + 2100); // past the state cache, within the model cache
    await setup.state();
    vi.useRealTimers();
    expect(calls.filter((call) => call.includes('models'))).toEqual(['codex debug models', 'agy models']);
  });

  it('lists no models for a CLI that is signed out', async () => {
    const { run, calls } = runner({ 'codex --version': { code: 0, output: 'codex-cli 0.154.0' }, 'codex login status': { code: 1, output: 'Not logged in' } });
    expect((await new AgentSetup(run).state())[1]).toEqual({ provider: 'codex', installed: true, version: 'codex-cli 0.154.0', loggedIn: false });
    expect(calls).not.toContain('codex debug models');
  });
});
