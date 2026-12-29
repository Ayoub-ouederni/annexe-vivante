// What the largest sheets really cost on the test network, for docs/COSTS.md.
//
//   SAVE_SHEETS=<folder> cargo test -p schedule --test costs shape
//   npm run measure -- <folder>

import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { rpc, scValToNative } from '@stellar/stellar-sdk';
import { ONE } from '../web/src/lib/amounts';
import { sha256 } from '../web/src/lib/bytes';
import { Network, RPC } from '../web/src/lib/network';
import { createSession, openSession, withAddresses } from '../web/src/lib/session';
import { Token } from '../web/src/lib/token';
import { loadDeployment, loadEngine } from './terminal';

const folder = process.argv[2];
if (!folder) throw new Error('Which folder? See the top of scripts/measure.ts.');
const open = async (name: string) => new Uint8Array(await readFile(join(folder, name)));
const world = { network: new Network(), engine: await loadEngine(), deployment: await loadDeployment() };
const token = new Token(world.network, world.deployment.token.address);
const server = new rpc.Server(RPC);

/** Millions of instructions that the network counted for a transaction. */
async function cost(hash: string): Promise<string> {
  const found = await server.getTransaction(hash);
  if (found.status !== rpc.Api.GetTransactionStatus.SUCCESS) throw new Error(`${hash}: ${found.status}`);
  for (const event of found.diagnosticEventsXdr ?? []) {
    const { topics, data } = event.event.body.v0;
    if (`${topics.map(scValToNative)}` === 'core_metrics,cpu_insn') {
      return `${(Number(scValToNative(data)) / 1e6).toFixed(0)} M`;
    }
  }
  return 'unknown';
}

const names = (await readdir(folder)).filter((name) => name.endsWith('.first.xlsx')).sort();
for (const name of names) {
  const shape = name.replace('.first.xlsx', '');
  const saved = await createSession(world, { title: shape, file: await open(name), keeper: 0 }).catch(
    // New addresses make a file a little longer, and some have no room left at all.
    (error) => console.log(`| ${shape} | ${error.message} |`),
  );
  if (!saved) continue;
  const { schedule, people, buyer, keeper, file, transactions } = openSession(world.network, saved);
  const others = people.filter((person) => person !== keeper);
  // Somebody alone in their table signs by proposing.
  const signed = others.length > 0 ? await schedule.sign(others, await sha256(file), keeper) : null;
  const addresses = people.map((person) => person.address);
  const next = withAddresses(world.engine, await open(`${shape}.next.xlsx`), addresses);
  const proposed = await schedule.propose(keeper, next!);
  if (proposed.value.kind === 'refused') throw new Error(`${shape}: ${proposed.value.refusal.reason}`);
  await token.transfer(buyer, schedule.address, 18_400n * ONE);
  const shared = await schedule.distribute(buyer);
  const hashes = [transactions.at(-1)!.hash, signed?.hash, proposed.hash, shared.hash];
  const costs = await Promise.all(hashes.map((hash) => hash && cost(hash)));
  console.log(`| ${[shape, ...costs, `${proposed.hash}`].join(' | ')} |`);
}
