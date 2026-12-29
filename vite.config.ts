// The page. The files it reads stay where they are in the repository: see scripts/files.mjs.
import preact from '@preact/preset-vite';
import { defineConfig, type Plugin } from 'vite';
import { answer } from './scripts/files.mjs';

const files: Plugin = {
  name: 'files',
  configureServer(server) {
    server.middlewares.use(async (request, response, next) => {
      if (!(await answer(new URL(request.url ?? '/', 'http://page').pathname, response))) next();
    });
  },
};

export default defineConfig({
  root: 'web',
  base: './',
  plugins: [preact(), files],
  server: { port: 4102, strictPort: true },
  build: {
    outDir: '../prebuilt/page',
    emptyOutDir: true,
    target: 'es2022',
    // Wallets are only loaded by those who connect one.
    chunkSizeWarningLimit: 1500,
  },
});
