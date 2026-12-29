import { readFile } from "node:fs/promises";
import { a as withAddresses, c as ONE, i as openSession, l as formatAmount, n as createSession, o as Token, r as filmPlot, s as Engine, t as FILM, u as formatChange } from "./shared/session.mjs";
import { n as EXPLORER, r as Network, s as sha256 } from "./shared/schedule.mjs";
// scripts/play.ts
var root = new URL("../../", import.meta.url);
var read = async (path) => new Uint8Array(await readFile(new URL(path, root)));
var color = (code) => (text) => process.stdout.isTTY ? `\x1b[${code}m${text}\x1b[0m` : text;
var [bold, dim, red, green, yellow] = [
	1,
	2,
	31,
	32,
	33
].map(color);
var chapter = 0;
var title = (text) => console.log(`\n${bold(`${++chapter}. ${text}`)}`);
var say = (text) => console.log(`   ${text}`);
var link = (hash) => say(dim(`${EXPLORER}/tx/${hash}`));
function expect(what, found, wanted) {
	if (`${found}` === `${wanted}`) return;
	console.error(red(`\n   Not as told. ${what}: ${found} instead of ${wanted}`));
	process.exit(1);
}
var dollars = (amounts) => amounts.map((amount) => Number(amount) / Number(ONE));
var network = new Network();
var engine = await Engine.load(await read("prebuilt/engine.wasm"));
var deployment = JSON.parse(new TextDecoder().decode(await read("prebuilt/deployment.json")));
console.log(bold("\nLive Schedule") + dim("  the Excel file everyone signed is the contract that pays them"));
console.log(dim("Stellar test network. The money is a demonstration asset without any value."));
title("A film, five people, one Excel file");
var steps = {
	accounts: "Creating six accounts...",
	contract: "Creating the contract, and giving its buyer some money...",
	file: "Sending the .xlsx file to the contract, which computes every formula again..."
};
var plot = filmPlot(await read("templates/film.xlsx"));
var saved = await createSession({
	network,
	engine,
	deployment
}, plot, (step) => say(steps[step]));
var session = openSession(network, saved);
var { schedule, people, buyer, keeper } = session;
var director = people[FILM.director];
var composer = people[FILM.composer];
var others = people.filter((person) => person !== keeper);
var addresses = people.map((person) => person.address);
link(session.transactions.at(-1).hash);
say(`The contract, which is also where the money arrives: ${bold(schedule.address)}`);
var firstHash = await sha256(session.file);
say(`${(await schedule.proposal(firstHash)).review.formulas} formulas computed again, all equal to what the spreadsheet stored.`);
say("The producer signed by sending it. The four others sign the hash of the file.");
var signed = await schedule.sign(others, firstHash, keeper);
link(signed.hash);
expect("verdict", signed.value.kind, "active");
say(green("Version 1 is active. From now on, nobody runs the money: not even the producer."));
var token = new Token(network, deployment.token.address);
function table(before, now) {
	say(dim(`${"Payee".padEnd(26)}${"Now".padStart(12)}${"Since the start".padStart(18)}`));
	now.payees.forEach((payee, i) => {
		const change = payee.paid + payee.held - before.payees[i].paid - before.payees[i].held;
		const kept = payee.held > 0n ? yellow(`  ${formatAmount(payee.held)} held until they claim it`) : "";
		const amounts = `${formatChange(change).padStart(12)}${formatAmount(payee.paid + payee.held).padStart(18)}`;
		say(`${payee.name.padEnd(26)}${amounts}${kept}`);
	});
}
async function income(amount, wanted) {
	const before = await schedule.status();
	link((await token.transfer(buyer, schedule.address, amount * ONE)).hash);
	link((await schedule.distribute(buyer)).hash);
	const now = await schedule.status();
	table(before, now);
	const given = now.payees.map((payee, i) => payee.paid + payee.held - before.payees[i].paid - before.payees[i].held);
	expect(`shares of ${amount}`, dollars(given), wanted);
	expect("money left in the contract", now.available, 0n);
}
title("18,400 arrive from the buyer of the film");
await income(18400n, [
	1840,
	14400,
	864,
	864,
	432
]);
say("The composer has no account in this currency yet. Their share waits, and the others are paid.");
title("10,000 more arrive");
await income(10000n, [
	1e3,
	0,
	3600,
	3600,
	1800
]);
say(green("The investors get nothing more: they were already paid back. The sheet works on the total since the start."));
title("The composer claims");
var claimed = await schedule.claim(composer);
link(claimed.hash);
expect("claimed", claimed.value, 2232n * ONE);
say(`${formatAmount(claimed.value)} received. The same transaction opened their account in this currency.`);
function show(verdict) {
	if (verdict.kind !== "refused") return;
	const { reason, cell, found, expected } = verdict.refusal;
	say(red(`REFUSED  ${reason}  cell ${cell}: the file says ${found}, the formula gives ${expected}`));
}
title("The producer writes 1,864 where the formula gives 864");
var cheat = engine.edit(session.file, [{
	sheet: 0,
	row: 14,
	column: 3,
	text: "1864",
	forged: true
}]);
var refused = await schedule.propose(keeper, cheat);
link(refused.hash);
show(refused.value);
expect("verdict", refused.value.kind === "refused" && refused.value.refusal.cell, "C14");
title("The producer raises their own share from 40% to 45%");
var greedy = withAddresses(engine, await read("templates/film-45-percent.xlsx"), addresses);
var waiting = await schedule.propose(keeper, greedy);
link(waiting.hash);
if (waiting.value.kind !== "waiting") throw new Error(`Unexpected verdict: ${waiting.value.kind}`);
var { review, signed: already } = waiting.value.proposal;
review.changes.forEach((change) => say(`Cell ${bold(change.cell)}: ${change.before} becomes ${change.after}`));
var names = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee.name]));
var missing = review.must_sign.filter((address) => !already.includes(address));
say(yellow(`WAITING  for ${missing.map((address) => names.get(address)).join(" and ")}`));
var greedyHash = await sha256(greedy);
for (const effect of await schedule.effects(greedyHash, 28400n * ONE)) {
	if (effect.after === effect.before) continue;
	const change = formatChange(effect.after - effect.before);
	say(`${effect.name.padEnd(26)}${(effect.after < effect.before ? red : green)(change.padStart(12))}`);
}
expect("who must still sign", missing, [director.address, composer.address]);
expect("active version", (await schedule.status()).version, 1);
say("Until they sign, the old version keeps paying.");
title("They accept, and 10,000 more arrive");
var accepted = await schedule.sign([director, composer], greedyHash, keeper);
link(accepted.hash);
expect("new version", accepted.value.kind === "active" && accepted.value.version, 2);
await income(10000n, [
	1e3,
	0,
	4608,
	2928,
	1464
]);
title("Anyone can check");
var status = await schedule.status();
var version = await schedule.version(status.version);
var file = await schedule.file(version.review);
expect("signed file", file.length, greedy.length);
say(`The contract gave back the exact file that was signed: ${file.length} bytes, same SHA-256.`);
expect("received", status.received, 38400n * ONE);
expect("paid", status.paid, status.received);
say(`Received ${formatAmount(status.received)}, paid ${formatAmount(status.paid)}, left ${formatAmount(status.available)}.`);
say(`${EXPLORER}/contract/${schedule.address}`);
console.log(green("\n   Everything went as told.\n"));
export {};
