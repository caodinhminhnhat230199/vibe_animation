import { join } from 'node:path';
import { defineConfig } from 'vitest/config';

const at = (path: string) => join(import.meta.dirname, path);

export default defineConfig({
  esbuild: { jsx: 'automatic' },
  build: { rollupOptions: { input: { main: at('index.html'), view: at('view.html') } } },
  test: { environment: 'node', include: ['test/**/*.test.{ts,tsx}'] },
});
