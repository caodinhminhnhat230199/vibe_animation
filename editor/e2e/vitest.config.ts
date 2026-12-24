import { defineConfig } from 'vitest/config';

// One browser, one server: run with `pnpm --filter @vbie/editor test:e2e`.
export default defineConfig({ test: { root: import.meta.dirname, environment: 'node', testTimeout: 30_000, hookTimeout: 60_000 } });
