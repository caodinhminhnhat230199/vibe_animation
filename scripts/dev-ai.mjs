import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createServer } from 'node:net';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const rebuildWasm = process.argv.includes('--rebuild-wasm');
const wasmTargets = [
  resolve(root, 'runtimes/web/src/wasm/vbie_wasm_bg.wasm'),
  resolve(root, 'editor/src/wasm/vbie_editor_wasm_bg.wasm'),
];

function probeHost(port, host) {
  return new Promise((resolveProbe) => {
    const server = createServer();
    server.unref();
    server.once('error', (error) => {
      resolveProbe(error.code === 'EADDRNOTAVAIL');
    });
    server.once('listening', () => {
      server.close(() => resolveProbe(true));
    });
    server.listen(port, host);
  });
}

async function isPortFree(port, hosts) {
  for (const host of hosts) {
    if (!(await probeHost(port, host))) return false;
  }
  return true;
}

async function findFreePort(start, hosts, maxOffset = 20) {
  if (!Number.isInteger(start) || start < 1 || start > 65535) {
    throw new Error(`Invalid port: ${start}`);
  }
  const end = Math.min(65535, start + maxOffset);
  for (let port = start; port <= end; port++) {
    if (await isPortFree(port, hosts)) return port;
  }
  throw new Error(`No free port found in range ${start}..${end}`);
}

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

const requestedGatewayPort = Number(process.env.VBIE_AI_PORT ?? 8787);
const requestedEditorPort = Number(process.env.VBIE_EDITOR_PORT ?? 5173);
const gatewayPort = await findFreePort(requestedGatewayPort, ['127.0.0.1']);
const editorPort = await findFreePort(requestedEditorPort, ['127.0.0.1', '::1']);

if (gatewayPort !== requestedGatewayPort) {
  console.log(`[dev:ai] Port ${requestedGatewayPort} is busy; using gateway port ${gatewayPort}.`);
}
if (editorPort !== requestedEditorPort) {
  console.log(`[dev:ai] Port ${requestedEditorPort} is busy; using editor port ${editorPort}.`);
}

const editorOrigin = process.env.VBIE_AI_ORIGIN ?? `http://localhost:${editorPort}`;
const gatewayUrl = process.env.VITE_VBIE_AGENT_URL ?? `http://127.0.0.1:${gatewayPort}`;

console.log(`[dev:ai] Gateway: ${gatewayUrl} (VBIE_AI_ORIGIN=${editorOrigin})`);
console.log(`[dev:ai] Editor:  http://localhost:${editorPort}`);

const gateway = spawn('pnpm', ['--filter', '@vbie/agent-gateway', 'start'], {
  cwd: root,
  stdio: 'inherit',
  env: {
    ...process.env,
    VBIE_AI_PORT: String(gatewayPort),
    VBIE_AI_ORIGIN: editorOrigin,
  },
});
const editor = spawn(
  'pnpm',
  ['--filter', '@vbie/editor', 'dev', '--host', 'localhost', '--port', String(editorPort), '--strictPort'],
  {
    cwd: root,
    stdio: 'inherit',
    env: {
      ...process.env,
      VITE_VBIE_AGENT_URL: gatewayUrl,
    },
  },
);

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
