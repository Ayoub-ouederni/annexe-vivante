// Keeps the example alive on the test network for as long as it allows, about six months.

import { readFile } from 'node:fs/promises';
import { contract, Keypair } from '@stellar/stellar-sdk';
import type { Deployment } from '../web/src/lib/deployment';
import { EXPLORER, Network, PASSPHRASE } from '../web/src/lib/network';
import { Schedule } from '../web/src/lib/schedule';

const file = await readFile(new URL('../deployment.json', import.meta.url), 'utf8');
const { example }: Deployment = JSON.parse(file);
const network = new Network();
const anybody = new contract.KeypairSigner(Keypair.random(), PASSPHRASE);
await network.fund(anybody.address);
const { hash } = await new Schedule(network, example.address).extend(anybody);
console.log(`Extended: ${EXPLORER}/tx/${hash}`);
