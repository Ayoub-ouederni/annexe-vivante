// `npm start`: serves the page already built in prebuilt/page. Needs nothing but Node.
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname } from 'node:path';
import { answer } from './files.mjs';

const PORT = Number(process.env.PORT ?? 4102);
const page = new URL('../prebuilt/page/', import.meta.url);
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
};

const server = createServer(async (request, response) => {
  const { pathname } = new URL(request.url ?? '/', 'http://page');
  if (await answer(pathname, response)) return;
  const file = new URL(`.${pathname === '/' ? '/index.html' : pathname}`, page);
  const type = TYPES[extname(file.pathname)];
  const content =
    type && file.pathname.startsWith(page.pathname) ? await readFile(file).catch(() => null) : null;
  response.writeHead(content ? 200 : 404, { 'content-type': content ? type : 'text/plain' });
  response.end(content ?? 'Not found');
});

server.on('error', (error) => {
  if (error.code !== 'EADDRINUSE') throw error;
  console.error(`Port ${PORT} is taken. Try: PORT=4103 npm start`);
  process.exit(1);
});
server.listen(PORT, '127.0.0.1', () => console.log(`Live Schedule: http://localhost:${PORT}`));
