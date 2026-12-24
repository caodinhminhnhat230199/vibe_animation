import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, isAbsolute, join } from 'node:path';
import { afterAll, describe, expect, it } from 'vitest';
import { resolveCommand, spawnCommand, stopCommand } from '../src/command.js';
import { runCommand } from '../src/setup.js';

const root = mkdtempSync(join(tmpdir(), 'vbie command '));
afterAll(() => rmSync(root, { recursive: true, force: true, maxRetries: 5 }));

function put(path: string, text = ''): string {
  const file = join(root, path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
  return file;
}
/** What npm writes for a package's command. */
const shim = (target: string) => '@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\n'
  + 'IF EXIST "%dp0%\\node.exe" (\r\n  SET "_prog=%dp0%\\node.exe"\r\n) ELSE (\r\n  SET "_prog=node"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\n'
  + `endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\\${target}" %*\r\n`;
const path = (...dirs: string[]) => dirs.map((dir) => join(root, dir)).join(';');

describe('resolveCommand', () => {
  it('leaves names to the system outside Windows', () => {
    expect(resolveCommand('codex', 'darwin', path('npm'))).toEqual({ file: 'codex', args: [] });
  });

  it('starts an .exe, or the program behind an npm .cmd file, from the first folder that has one', () => {
    const exe = put('bin/claude.exe');
    const script = put('npm/node_modules/@openai/codex/bin/codex.js');
    const packed = put('npm/node_modules/claude-code/bin/claude.exe');
    put('npm/codex.cmd', shim('node_modules\\@openai\\codex\\bin\\codex.js'));
    put('npm/claude.cmd', '@"%~dp0\\node_modules\\claude-code\\bin\\claude.exe"   %*\r\n');
    expect(resolveCommand('codex', 'win32', path('missing', 'npm'))).toEqual({ file: process.execPath, args: [script] });
    expect(resolveCommand('claude', 'win32', path('npm', 'bin'))).toEqual({ file: packed, args: [] });
    expect(resolveCommand('claude', 'win32', `;"${join(root, 'bin')}";${path('npm')}`)).toEqual({ file: exe, args: [] });
  });

  it('gives a missing path when nothing on the PATH can be started, so the CLI counts as missing', () => {
    put('broken/agy.cmd', '@echo off\r\nstart agy %*\r\n');
    put('stale/agy.cmd', shim('node_modules\\agy\\gone.js'));
    const { file, args } = resolveCommand('agy', 'win32', path('broken', 'stale'));
    expect(args).toEqual([]);
    expect(isAbsolute(file) && !existsSync(file)).toBe(true); // a bare name could start an app alias
  });

  it('passes over app aliases and folders it cannot read', () => {
    put('Microsoft/WindowsApps/claude.exe');
    const exe = put('late/claude.exe');
    expect(resolveCommand('claude', 'win32', `bad\0folder;${path('Microsoft/WindowsApps', 'late')}`)).toEqual({ file: exe, args: [] });
    expect(resolveCommand('claude', 'win32', path('Microsoft/WindowsApps/')).file).toContain('not-installed');
  });
});

describe('spawnCommand', () => {
  it('passes arguments as they are, and ends the CLI', async () => {
    const args = ['', 'a "b" %PATH% & calc', 'x="y"', '{"k":"v\\\\"}'];
    const child = spawnCommand('node', ['-e', 'console.log(JSON.stringify(process.argv.slice(1))); setInterval(() => {}, 1000)', '--', ...args],
      { stdio: ['ignore', 'pipe', 'inherit'] });
    const closed = new Promise((resolve) => child.on('close', resolve));
    const said = await new Promise<string>((resolve) => child.stdout!.once('data', (chunk: Buffer) => resolve(chunk.toString())));
    expect(JSON.parse(said)).toEqual(args);
    stopCommand(child, 'SIGTERM');
    await closed;
  });

  it('reports a setup command\'s exit, a missing one, and one that takes too long', async () => {
    expect(await runCommand('node', ['-e', 'console.log("hi"); process.exit(3)'], 10_000)).toEqual({ code: 3, output: 'hi\n\n', stdout: 'hi\n' });
    expect((await runCommand('vbie-no-such-cli', [], 10_000)).code).toBe(-1);
    expect((await runCommand('node', ['-e', 'setInterval(() => {}, 1000)'], 300)).code).not.toBe(0);
  });

  it.runIf(process.platform === 'win32')('starts an npm CLI and ends what it started too', async () => {
    const inner = 'console.log(process.pid); setInterval(() => {}, 1000)';
    put('npm/tool.js', `require('node:child_process').spawn(process.execPath, ['-e', ${JSON.stringify(inner)}], { stdio: 'inherit' });`);
    put('npm/tool.cmd', shim('tool.js'));
    const { file, args } = resolveCommand('tool', 'win32', path('npm'));
    const child = spawn(file, args, { stdio: ['ignore', 'pipe', 'inherit'] });
    const closed = new Promise((resolve) => child.on('close', resolve));
    const pid = Number(await new Promise<string>((resolve) => child.stdout!.once('data', (chunk: Buffer) => resolve(chunk.toString()))));
    stopCommand(child, 'SIGTERM');
    await closed; // stdout closes only when the grandchild is gone
    expect(() => process.kill(pid, 0)).toThrow();
  });
});
