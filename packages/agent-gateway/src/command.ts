/**
 * Starts and stops the agent CLIs on every OS. On Windows npm installs a CLI as a `.cmd` file, which Node starts
 * only through cmd.exe, where a prompt's quotes and `%` would be read as commands. What the file points at is
 * started instead, so arguments reach the CLI as they are.
 */
import { execFile, spawn, type ChildProcess, type SpawnOptions } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';

export type Spawner = (command: string, args: readonly string[], options: SpawnOptions) => ChildProcess;

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile();
  } catch {
    return false; // missing, or a folder or drive this user cannot read
  }
}

/** The program an npm `.cmd` file runs: its last `%dp0%\….js` or `.exe` that is not Node itself. */
function shimTarget(shim: string): string | undefined {
  const targets = [...readFileSync(shim, 'utf8').matchAll(/%~?dp0%?\\?([^"%\r\n]+\.(?:[cm]?js|exe))"/gi)]
    .map((match) => match[1]!).filter((path) => !/^node\.exe$/i.test(path));
  const target = targets.at(-1);
  return target === undefined ? undefined : join(dirname(shim), target.replaceAll('\\', '/'));
}

/**
 * The program and first arguments that start `command`. On Windows a CLI that is not on the PATH becomes a path that
 * does not exist: the bare name could start an app alias, such as the Claude Desktop app for `claude`.
 */
export function resolveCommand(command: string, platform: NodeJS.Platform = process.platform, path = process.env.PATH ?? ''):
  { file: string; args: string[] } {
  if (platform !== 'win32') return { file: command, args: [] };
  for (const entry of path.split(';')) {
    const dir = entry.trim().replace(/^"(.*)"$/, '$1');
    if (!dir || /[\\/]Microsoft[\\/]WindowsApps[\\/]?$/i.test(dir)) continue; // app aliases, not CLIs
    const exe = join(dir, `${command}.exe`);
    if (isFile(exe)) return { file: exe, args: [] };
    const shim = join(dir, `${command}.cmd`);
    const target = isFile(shim) ? shimTarget(shim) : undefined;
    if (target && isFile(target)) {
      return /\.exe$/i.test(target) ? { file: target, args: [] } : { file: process.execPath, args: [target] };
    }
  }
  return { file: join(dirname(process.execPath), 'not-installed', command), args: [] };
}

export const spawnCommand: Spawner = (command, args, options) => {
  const { file, args: first } = resolveCommand(command);
  return spawn(file, [...first, ...args], { ...options, windowsHide: true });
};

/** Ends a CLI. Windows has no signals: only `taskkill /T` also ends the processes the CLI started. */
export function stopCommand(child: ChildProcess, signal: 'SIGTERM' | 'SIGKILL', platform: NodeJS.Platform = process.platform): void {
  if (platform !== 'win32' || child.pid === undefined) {
    child.kill(signal);
    return;
  }
  execFile('taskkill', ['/pid', String(child.pid), '/T', '/F'], { windowsHide: true }, (error) => { if (error) child.kill(signal); });
}
