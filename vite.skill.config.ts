// The command of the skill, in one file that needs nothing but Node. The two engines are inside.
import { readFile } from 'node:fs/promises';
import { defineConfig, type Plugin } from 'vite';

const inside: Plugin = {
  name: 'wasm-inside',
  enforce: 'pre',
  async load(id) {
    const path = /^(.*\.wasm)\?base64$/.exec(id)?.[1];
    if (path) return `export default ${JSON.stringify(await readFile(path, 'base64'))};`;
  },
};

export default defineConfig({
  plugins: [inside],
  ssr: { noExternal: true },
  build: {
    ssr: true,
    outDir: 'skills/live-schedule',
    emptyOutDir: false,
    target: 'node20',
    minify: false,
    rolldownOptions: { input: 'scripts/schedule.ts', output: { entryFileNames: 'schedule.mjs' } },
  },
});
