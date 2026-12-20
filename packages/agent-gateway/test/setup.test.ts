import { describe, expect, it } from 'vitest';
import { AgentSetup, type CommandResult, type Runner } from '../src/setup.js';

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
    expect(await new AgentSetup(run).state()).toEqual([
      { provider: 'claude', installed: true, version: '2.1.346 (Claude Code)', loggedIn: true },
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
    const setup = new AgentSetup(run);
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

  it('installs Codex with Homebrew without Node, and says what is missing without either', async () => {
    const brew = runner({ 'brew --version': { code: 0, output: 'Homebrew 5.0.0' } });
    new AgentSetup(brew.run).start('codex', 'install');
    await tick();
    await tick();
    expect(brew.calls).toEqual(['npm --version', 'brew --version', 'brew install --cask codex']);

    const bare = new AgentSetup(runner({}).run);
    bare.start('codex', 'install');
    await tick();
    await tick();
    expect((await bare.state())[1]!.job).toEqual({ kind: 'install', state: 'failed', detail: 'Install Node.js or Homebrew first, then try again.' });
  });
});
