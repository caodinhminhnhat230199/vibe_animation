#!/usr/bin/env node
// Reproducible headless WASM grid benchmark for 1, 10, and 50 concurrent players.
// Usage: node scripts/bench-grid.mjs [--fixture bounce|kitchen-sink|multi-effects] [--frames 300]
import { readFileSync } from 'node:fs';
import { performance } from 'node:perf_hooks';
import initWasm, { WasmFile, WasmInstance } from '../runtimes/web/src/wasm/vbie_wasm.js';

const args = process.argv.slice(2);
const arg = (flag, fallback) => {
  const idx = args.indexOf(flag);
  return idx >= 0 && args[idx + 1] ? args[idx + 1] : fallback;
};

const fixturesArg = arg('--fixture', 'bounce,kitchen-sink,multi-effects').split(',');
const frames = Number(arg('--frames', '300')) || 300;
const counts = [1, 10, 50];

const wasmBytes = readFileSync(new URL('../runtimes/web/src/wasm/vbie_wasm_bg.wasm', import.meta.url));
await initWasm({ module_or_path: wasmBytes });

function percentile(sorted, p) {
  const idx = Math.min(sorted.length - 1, Math.floor(sorted.length * p));
  return sorted[idx];
}

for (const name of fixturesArg) {
  const raw = readFileSync(new URL(`../fixtures/${name}.vbie.json`, import.meta.url));
  const file = WasmFile.load(raw);
  console.log(`\nFixture: ${name}.vbie.json (${frames} frames)`);
  for (const n of counts) {
    const instances = Array.from({ length: n }, () => new WasmInstance(file, undefined, undefined));
    // Warmup
    for (let w = 0; w < 10; w++) {
      for (const inst of instances) {
        inst.advance(1 / 120);
        inst.draw(320, 240, 0);
      }
    }
    const timings = [];
    let peakBytes = 0;
    for (let f = 0; f < frames; f++) {
      const t0 = performance.now();
      for (const inst of instances) {
        inst.advance(1 / 120);
        const len = inst.draw(320, 240, 0);
        if (len > peakBytes) peakBytes = len;
      }
      timings.push(performance.now() - t0);
    }
    for (const inst of instances) inst.free();
    timings.sort((a, b) => a - b);
    const mean = timings.reduce((a, b) => a + b, 0) / timings.length;
    const p90 = percentile(timings, 0.9);
    const p99 = percentile(timings, 0.99);
    console.log(
      `  players=${String(n).padStart(2)} | mean=${mean.toFixed(3)}ms | p90=${p90.toFixed(3)}ms | p99=${p99.toFixed(3)}ms | peak_draw=${peakBytes}B`,
    );
  }
  file.free();
}
