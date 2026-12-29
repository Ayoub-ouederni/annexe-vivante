// Puts everything on the test network, from nothing: the code, the asset of the
// demonstration, and an example that has lived already. Writes prebuilt/deployment.json.
//
// The keys are made here and forgotten at the end. Nobody can change what is deployed.

import { readFile, writeFile } from 'node:fs/promises';
import { Address, Asset, contract, Keypair, Operation } from '@stellar/stellar-sdk';
import { ONE } from '../web/src/lib/amounts';
import { sha256, toHex } from '../web/src/lib/bytes';
import type { Deployment } from '../web/src/lib/deployment';
import { Engine } from '../web/src/lib/engine';
import { Network, PASSPHRASE } from '../web/src/lib/network';
import { createSession, KEEPER, NOT_READY, ROLES, withAddresses } from '../web/src/lib/session';
import { Token } from '../web/src/lib/token';

const root = new URL('../../', import.meta.url);
const read = async (path: string) => new Uint8Array(await readFile(new URL(path, root)));
const newSigner = () => new contract.KeypairSigner(Keypair.random(), PASSPHRASE);

const network = new Network();
const deployer = newSigner();
const issuer = newSigner();
const transactions: Deployment['example']['transactions'] = [];

function done<T extends { hash: string }>(what: string, receipt: T): T {
  console.log(`${what.padEnd(58)} ${receipt.hash}`);
  return receipt;
}

function note<T extends { hash: string }>(what: string, receipt: T): T {
  transactions.push({ what, hash: receipt.hash });
  return done(what, receipt);
}

await Promise.all([network.fund(deployer.address), network.fund(issuer.address)]);

// The code, once for all schedules.
const code = await read('prebuilt/schedule.wasm');
const faucetCode = await read('prebuilt/faucet.wasm');
done('Schedule code sent', await network.invoke(Operation.uploadContractWasm({ wasm: code }), deployer));
done('Faucet code sent', await network.invoke(Operation.uploadContractWasm({ wasm: faucetCode }), deployer));

// The asset, handed out by a contract. Then its creator loses all rights on it.
const asset = new Asset('DEMOUSD', issuer.address);
const created = await network.invoke(Operation.createStellarAssetContract({ asset }), issuer);
done('Asset created', created);
const token = new Token(network, Address.fromScVal(created.value!).toString());
const faucetCall = Operation.createCustomContract({
  address: Address.fromString(deployer.address),
  wasmHash: await sha256(faucetCode),
  constructorArgs: [Address.fromString(token.address).toScVal()],
  salt: crypto.getRandomValues(new Uint8Array(32)),
});
const faucet = done('Faucet created', await network.invoke(faucetCall, deployer));
const faucetAddress = Address.fromScVal(faucet.value!).toString();
done('Asset given to the faucet', await token.setAdministrator(issuer, faucetAddress));
done('Issuer locked', await network.send([Operation.setOptions({ masterWeight: 0 })], issuer));

const deployment: Deployment = {
  createdAt: new Date().toISOString(),
  codeHash: toHex(await sha256(code)),
  token: { code: asset.getCode(), issuer: issuer.address, address: token.address },
  faucet: faucetAddress,
  example: { address: '', transactions },
};

// The example: signed, paid twice, attacked once, and with a change waiting for signatures.
const engine = await Engine.load(await read('prebuilt/engine.wasm'));
const template = await read('templates/film.xlsx');
const { session } = await createSession({ network, engine, deployment, template }, 'The Long Shore', (step) =>
  console.log(`Example: ${step}`),
);
const { schedule, people, buyer } = session;
deployment.example.address = schedule.address;
session.transactions.forEach((one) => note(one.what, one));

const everyone = ROLES.map((role) => people[role]);
const keeper = people[KEEPER];
const others = everyone.filter((person) => person !== keeper);
const addresses = everyone.map((person) => person.address);
note(
  'First version signed by the four others',
  await schedule.sign(others, await sha256(session.file), keeper),
);

const pay = async (dollars: bigint) => {
  const amount = `${dollars.toLocaleString('en-US')} ${asset.getCode()}`;
  note(`${amount} arrive`, await token.transfer(buyer, schedule.address, dollars * ONE));
  return note(`${amount} shared`, await schedule.distribute(buyer));
};
const first = await pay(18_400n);
await pay(10_000n);

const forged = withForgedResult(session.file);
const refused = note('A forged result, refused', await schedule.propose(keeper, forged));
const greedy = withAddresses(engine, await read('templates/film-45-percent.xlsx'), addresses);
const waiting = note('A higher share for the producer, not signed', await schedule.propose(keeper, greedy));

function withForgedResult(file: Uint8Array): Uint8Array {
  return engine.edit(file, [{ sheet: 0, row: 14, column: 3, text: '1864', forged: true }])!;
}

// Everything must have gone as told, or the file is not written.
const status = await schedule.status();
const expect = (what: string, found: unknown, wanted: unknown) => {
  if (`${found}` !== `${wanted}`) throw new Error(`${what}: ${found} instead of ${wanted}`);
};
const dollars = (units: bigint) => Number(units) / Number(ONE);
expect(
  'first payments',
  first.value.map((one) => dollars(one.amount)),
  [1840, 14400, 864, 864, 432],
);
expect(
  'due',
  status.payees.map((one) => dollars(one.due)),
  [2840, 14400, 4464, 4464, 2232],
);
expect('held', status.payees[ROLES.indexOf(NOT_READY)].held, 2232n * ONE);
expect('forged file', refused.value.kind === 'refused' && refused.value.refusal.reason, 'value_forged');
expect('greedy file', waiting.value.kind, 'waiting');

done('Kept alive', await schedule.extend(buyer));
await writeFile(new URL('prebuilt/deployment.json', root), `${JSON.stringify(deployment, null, 2)}\n`);
console.log(`\nThe example: ${schedule.address}\nWritten in prebuilt/deployment.json`);
