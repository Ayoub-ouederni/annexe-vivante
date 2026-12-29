// What the scripts have in common: the files of the repository, and a way to talk.

import { readFile } from 'node:fs/promises';
import { ONE } from '../web/src/lib/amounts';
import type { Deployment } from '../web/src/lib/deployment';
import { Engine } from '../web/src/lib/engine';
import { EXPLORER } from '../web/src/lib/network';

/** The scripts run from prebuilt/cli. */
export const root = new URL('../../', import.meta.url);
export const read = async (path: string) => new Uint8Array(await readFile(new URL(path, root)));

export const loadEngine = async () => Engine.load(await read('prebuilt/engine.wasm'));
export const loadDeployment = async (): Promise<Deployment> =>
  JSON.parse(new TextDecoder().decode(await read('prebuilt/deployment.json')));

const color = (code: number) => (text: string) =>
  process.stdout.isTTY ? `\x1b[${code}m${text}\x1b[0m` : text;
export const [bold, dim, red, green, yellow] = [1, 2, 31, 32, 33].map(color);

let chapter = 0;
export const title = (text: string) => console.log(`\n${bold(`${++chapter}. ${text}`)}`);
export const say = (text: string) => console.log(`   ${text}`);
export const link = (hash: string) => say(dim(`${EXPLORER}/tx/${hash}`));

/** Stops everything if something is not as told. */
export function expect(what: string, found: unknown, wanted: unknown) {
  if (`${found}` === `${wanted}`) return;
  console.error(red(`\n   Not as told. ${what}: ${found} instead of ${wanted}`));
  process.exit(1);
}

export const dollars = (units: bigint) => Number(units) / Number(ONE);
