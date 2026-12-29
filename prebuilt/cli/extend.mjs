import { readFile } from "node:fs/promises";
import { k as Keypair, l as KeypairSigner } from "./shared/spec.mjs";
import { i as PASSPHRASE, n as EXPLORER, r as Network, t as Schedule } from "./shared/schedule.mjs";
// scripts/extend.ts
var file = await readFile(new URL("../deployment.json", import.meta.url), "utf8");
var { example } = JSON.parse(file);
var network = new Network();
var anybody = new KeypairSigner(Keypair.random(), PASSPHRASE);
await network.fund(anybody.address);
var { hash } = await new Schedule(network, example.address).extend(anybody);
console.log(`Extended: ${EXPLORER}/tx/${hash}`);
export {};
