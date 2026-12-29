import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";
import { S as scValToNative, g as RpcServer, y as Api } from "./lib-spec.mjs";
import { D as ONE, _ as Network, o as loadDeployment, s as loadEngine, w as sha256, y as RPC } from "./lib-terminal.mjs";
import { a as withAddresses, i as openSession, n as createSession, o as Token } from "./lib-session.mjs";
// scripts/measure.ts
var folder = process.argv[2];
if (!folder) throw new Error("Which folder? See the top of scripts/measure.ts.");
var open = async (name) => new Uint8Array(await readFile(join(folder, name)));
var world = {
	network: new Network(),
	engine: await loadEngine(),
	deployment: await loadDeployment()
};
var token = new Token(world.network, world.deployment.token.address);
var server = new RpcServer(RPC);
/** Millions of instructions that the network counted for a transaction. */
async function cost(hash) {
	const found = await server.getTransaction(hash);
	if (found.status !== Api.GetTransactionStatus.SUCCESS) throw new Error(`${hash}: ${found.status}`);
	for (const event of found.diagnosticEventsXdr ?? []) {
		const { topics, data } = event.event.body.v0;
		if (`${topics.map(scValToNative)}` === "core_metrics,cpu_insn") return `${(Number(scValToNative(data)) / 1e6).toFixed(0)} M`;
	}
	return "unknown";
}
var names = (await readdir(folder)).filter((name) => name.endsWith(".first.xlsx")).sort();
for (const name of names) {
	const shape = name.replace(".first.xlsx", "");
	const saved = await createSession(world, {
		title: shape,
		file: await open(name),
		keeper: 0
	}).catch((error) => console.log(`| ${shape} | ${error.message} |`));
	if (!saved) continue;
	const { schedule, people, buyer, keeper, file, transactions } = openSession(world.network, saved);
	const others = people.filter((person) => person !== keeper);
	const signed = others.length > 0 ? await schedule.sign(others, await sha256(file), keeper) : null;
	const addresses = people.map((person) => person.address);
	const next = withAddresses(world.engine, await open(`${shape}.next.xlsx`), addresses);
	const proposed = await schedule.propose(keeper, next);
	if (proposed.value.kind === "refused") throw new Error(`${shape}: ${proposed.value.refusal.reason}`);
	await token.transfer(buyer, schedule.address, 18400n * ONE);
	const shared = await schedule.distribute(buyer);
	const hashes = [
		transactions.at(-1).hash,
		signed?.hash,
		proposed.hash,
		shared.hash
	];
	const costs = await Promise.all(hashes.map((hash) => hash && cost(hash)));
	console.log(`| ${[
		shape,
		...costs,
		`${proposed.hash}`
	].join(" | ")} |`);
}
export {};
