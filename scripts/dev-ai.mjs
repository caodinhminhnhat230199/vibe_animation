import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const rebuildWasm = process.argv.includes('--rebuild-wasm');
const wasmTargets = [
  resolve(root, 'runtimes/web/src/wasm/vbie_wasm_bg.wasm'),
  resolve(root, 'editor/src/wasm/vbie_editor_wasm_bg.wasm'),
];

function runStep(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit' });
  if (result.status !== 0) process.exit(result.status ?? 1);
}

if (rebuildWasm || wasmTargets.some((path) => !existsSync(path))) {
  console.log('[dev:ai] Building WASM artifacts...');
  runStep('sh', ['scripts/build-wasm.sh']);
  runStep('sh', ['scripts/build-editor-wasm.sh']);
}

console.log('[dev:ai] Building @vbie/agent-gateway...');
runStep('pnpm', ['--filter', '@vbie/agent-gateway', 'build']);

const port = process.env.VBIE_AI_PORT ?? '8787';
console.log(`[dev:ai] Starting AI gateway on http://127.0.0.1:${port}`);
console.log('[dev:ai] Starting editor on http://localhost:5173');

const gateway = spawn('pnpm', ['--filter', '@vbie/agent-gateway', 'start'], {
  cwd: root,
  stdio: 'inherit',
});
const editor = spawn('pnpm', ['--filter', '@vbie/editor', 'dev', '--port', '5173'], {
  cwd: root,
  stdio: 'inherit',
});

let closing = false;
function shutdown(code = 0) {
  if (closing) return;
  closing = true;
  gateway.kill('SIGTERM');
  editor.kill('SIGTERM');
  setTimeout(() => process.exit(code), 300).unref();
}

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => shutdown(0));
}
gateway.on('exit', (code) => {
  if (!closing) {
    console.error(`[dev:ai] Gateway exited (${code ?? 0}), stopping editor.`);
    shutdown(code ?? 1);
  }
});
editor.on('exit', (code) => {
  if (!closing) {
    console.error(`[dev:ai] Editor exited (${code ?? 0}), stopping gateway.`);
    shutdown(code ?? 1);
  }
});
