// The scripts, each in one file without dependencies.
import { defineConfig } from 'vite';

export default defineConfig({
  ssr: { noExternal: true },
  build: {
    ssr: true,
    outDir: 'prebuilt/cli',
    emptyOutDir: true,
    target: 'node20',
    minify: false,
    rolldownOptions: {
      input: ['deploy', 'play', 'attack', 'extend', 'measure', 'usdc'].map((name) => `scripts/${name}.ts`),
      output: { entryFileNames: '[name].mjs', chunkFileNames: 'lib-[name].mjs' },
    },
  },
});
