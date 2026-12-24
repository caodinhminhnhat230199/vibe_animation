import { join } from 'node:path';
import { build, type Plugin, type Rollup } from 'vite';
import { defineConfig } from 'vitest/config';

const at = (path: string) => join(import.meta.dirname, path);

/** `virtual:vbie-viewer`: the viewer bundled into one script, WASM included, as a string for exported web pages. */
function viewerScript(): Plugin {
  const id = 'virtual:vbie-viewer';
  return {
    name: 'vbie-viewer',
    resolveId: (source) => (source === id ? `\0${id}` : undefined),
    async load(loaded) {
      if (loaded !== `\0${id}`) return undefined;
      const out = await build({
        configFile: false, logLevel: 'error', publicDir: false,
        build: { write: false, lib: { entry: at('src/viewer/main.ts'), formats: ['iife'], name: 'vbieViewer' } },
      }) as Rollup.RollupOutput[];
      const chunk = out[0]!.output.find((f) => f.type === 'chunk')!;
      return `export default ${JSON.stringify(chunk.code)}`;
    },
  };
}

export default defineConfig({
  plugins: [viewerScript()],
  esbuild: { jsx: 'automatic' },
  build: { rollupOptions: { input: { main: at('index.html'), view: at('view.html') } } },
  test: { environment: 'node', include: ['test/**/*.test.{ts,tsx}'] },
});
