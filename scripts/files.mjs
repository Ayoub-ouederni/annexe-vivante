// The files the page reads at /files/, taken where they are in the repository.
import { readFile } from 'node:fs/promises';

const root = new URL('../', import.meta.url);
const FOLDERS = ['prebuilt/', 'templates/', 'templates/cheats/'];
const TYPES = {
  wasm: 'application/wasm',
  json: 'application/json',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
};

/** Answers a request for one of these files. `false` if it is not one. */
export async function answer(path, response) {
  const match = /^\/files\/([a-z0-9-]+\.(wasm|json|xlsx))$/.exec(path);
  if (!match) return false;
  for (const folder of FOLDERS) {
    const content = await readFile(new URL(folder + match[1], root)).catch(() => null);
    if (!content) continue;
    response.writeHead(200, { 'content-type': TYPES[match[2]], 'cache-control': 'no-cache' });
    response.end(content);
    return true;
  }
  return false;
}
