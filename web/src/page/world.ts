// Everything the page needs before it can do something.

import type { Deployment } from '../lib/deployment';
import { Engine } from '../lib/engine';
import { Network } from '../lib/network';

export interface World {
  engine: Engine;
  network: Network;
  deployment: Deployment;
  film: Uint8Array;
}

export async function loadFile(name: string): Promise<Uint8Array> {
  const answer = await fetch(`./files/${name}`);
  if (!answer.ok) throw new Error(`${name} is missing.`);
  return new Uint8Array(await answer.arrayBuffer());
}

export async function loadWorld(): Promise<World> {
  const [wasm, deployment, film] = await Promise.all([
    loadFile('engine.wasm'),
    loadFile('deployment.json'),
    loadFile('film.xlsx'),
  ]);
  return {
    engine: await Engine.load(wasm as BufferSource),
    network: new Network(),
    deployment: JSON.parse(new TextDecoder().decode(deployment)),
    film,
  };
}

/** Lets the visitor keep a file. */
export function download(file: Uint8Array, name: string) {
  const type = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([file as BlobPart], { type }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
}

export const shortAddress = (address: string) => `${address.slice(0, 4)}…${address.slice(-4)}`;
