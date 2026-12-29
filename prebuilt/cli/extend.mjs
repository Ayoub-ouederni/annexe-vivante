import { _ as Network, g as EXPLORER, o as loadDeployment, x as newSigner } from "./lib-terminal.mjs";
import { t as keepAlive } from "./lib-keep.mjs";
// scripts/extend.ts
var deployment = await loadDeployment();
var network = new Network();
var anybody = newSigner();
await network.fund(anybody.address);
await keepAlive(network, deployment, anybody);
console.log(`Extended: ${EXPLORER}/contract/${deployment.example.address}`);
export {};
