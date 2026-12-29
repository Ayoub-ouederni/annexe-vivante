// Keeps the demonstration alive on the test network for as long as it allows, about six months.

import { EXPLORER, Network, newSigner } from '../web/src/lib/network';
import { keepAlive } from './keep';
import { loadDeployment } from './terminal';

const deployment = await loadDeployment();
const network = new Network();
const anybody = newSigner();
await network.fund(anybody.address);
await keepAlive(network, deployment, anybody);
console.log(`Extended: ${EXPLORER}/contract/${deployment.example.address}`);
