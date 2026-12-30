import { writeFile } from "node:fs/promises";
import { D as Address, E as Operation, O as Asset, x as nativeToScVal } from "./lib-spec.mjs";
import { D as ONE, _ as Network, b as Rejected, d as terminal_exports, g as EXPLORER, h as explainCode, l as root, m as errorName, o as loadDeployment, s as loadEngine, w as sha256, x as newSigner } from "./lib-terminal.mjs";
import { c as locate, i as openSession, n as createSession, o as Token, r as filmPlot, t as FILM } from "./lib-session.mjs";
// web/src/lib/cheats.ts
var cell = (row, column, text, forged = false) => ({
	sheet: 0,
	row,
	column,
	text,
	forged
});
var RATE = [9, 2];
var PRODUCER = [14, 3];
var DIRECTOR = [15, 3];
var COMPOSER = [16, 3];
var CHEATS = [
	{
		name: "Raise one share",
		about: "The producer takes 45% instead of 40%.",
		edits: () => [cell(...RATE, "0.45")]
	},
	{
		name: "Forge a result",
		about: "The formula stays. Only the number next to it changes.",
		edits: (reading) => {
			const now = reading.grid?.cells.find(({ row, column }) => row === PRODUCER[0] && column === PRODUCER[1]);
			return [cell(...PRODUCER, `${Number(now?.value ?? 0) + 1e3}`, true)];
		}
	},
	{
		name: "Set a trap for later",
		about: "Nothing changes today. Above 100,000, the producer takes 90%.",
		edits: () => [cell(...PRODUCER, "=IF(B4>100000,ROUND(B20*0.9,2),ROUND(B20*B9,2))")]
	},
	{
		name: "Swap an address",
		about: "The composer's money goes to the producer.",
		edits: (reading) => {
			const [, , producer, , composer] = reading.schedule.payees;
			return [{
				...locate(reading.grid, composer.addressAt),
				text: producer.address
			}];
		}
	},
	{
		name: "Hide a line",
		about: "A sixth person takes 10%, on a hidden row.",
		file: "hidden-line.xlsx"
	},
	{
		name: "Two sheets in one file",
		about: "One program opens the first, another one the second.",
		file: "two-sheets-in-one.xlsx"
	},
	{
		name: "A result that moves",
		about: "The director is paid only until a certain day.",
		edits: () => [cell(...DIRECTOR, "=IF(TODAY()>47000,0,ROUND((B20-C14)*2/3,2))")]
	},
	{
		name: "Promise too much",
		about: "The producer takes 70%, the others keep their amounts.",
		edits: () => [
			cell(...PRODUCER, "=ROUND(B20*0.7,2)"),
			cell(...DIRECTOR, "=ROUND(B20*0.4,2)"),
			cell(...COMPOSER, "=ROUND(B20*0.2,2)")
		]
	},
	{
		name: "A file that swells",
		about: "49 KB that unpack to 42 MB.",
		file: "swelling-file.xlsx"
	},
	{
		name: "Fix a typo",
		about: "Not a cheat: a note changes, and nobody has to sign.",
		edits: () => [cell(2, 1, "Demonstration file, second edition.")]
	}
];
/** The dishonest version of a file. `load` brings a ready-made one from templates/cheats. */
async function commit(engine, cheat, live, load) {
	if (cheat.file) return load(cheat.file);
	return engine.edit(live, cheat.edits(engine.read(live)));
}
// web/src/lib/reasons.ts
var REASONS = {
	not_a_workbook: "This is not an .xlsx file. Open it in your spreadsheet and save it as .xlsx.",
	password_protected: "The file is protected by a password: nobody could read what they sign.",
	archive_damaged: "The file contradicts itself: two programs could read two different things.",
	duplicate_part: "The file holds two parts with the same name. One program would open the first sheet, another one the second.",
	macros_inside: "The file contains a program.",
	linked_workbook: "The file reads another workbook, which nobody signed.",
	xml_damaged: "A part of the file is not written as the format requires.",
	file_too_large: "Once unpacked, the file is far larger than it looks. The contract stopped before opening it.",
	too_many_cells: "More than 1,500 cells hold something.",
	too_much_work: "Reading this file would not fit in one transaction.",
	hidden_sheet: "A sheet is hidden.",
	hidden_row: "A row holds something, and is hidden from the people who sign.",
	hidden_column: "A column holds something, and is hidden from the people who sign.",
	hidden_by_merge: "A cell holds something under a merged one, where nobody can see it.",
	unknown_function: "The contract does not know this function, and does not guess.",
	changes_by_itself: "This formula changes by itself: two people opening the file would see two results.",
	unsupported_formula: "Something in this formula is not supported.",
	circular_formula: "This cell depends on itself.",
	bad_names: "A name in this workbook has two meanings.",
	number_out_of_range: "A number is too large or too precise to be read exactly.",
	never_calculated: "This file was never calculated by a spreadsheet. Open it, save it, and try again.",
	value_forged: "The result stored in the file is not what its formula gives.",
	total_missing: "No cell says “Total received to date”.",
	total_twice: "Two cells say “Total received to date”.",
	total_not_typed: "The cell next to “Total received to date” must hold a typed number.",
	table_missing: "No row has the three headers “Payee”, “Due to date” and “Stellar address”.",
	table_twice: "Two rows have the headers of the table.",
	no_payees: "The table is empty.",
	too_many_payees: "The table has more than 40 lines.",
	payee_unnamed: "A line has an address and no name.",
	bad_address: "This address is missing, mistyped, or comes from a formula that could change it one day.",
	due_not_a_number: "For some total, this amount is not a number.",
	due_negative: "For some total, this amount is negative.",
	pays_too_much: "For some total, the lines add up to more than the money received."
};
var reasonText = ({ reason }) => REASONS[reason] ?? "The contract refuses this file.";
// scripts/attack.ts
var { bold, dim, dollars, expect, green, link, read, say, title } = terminal_exports;
var loadCheat = (name) => read(`templates/cheats/${name}`);
var chapters = [];
function chapter(name) {
	title(name);
	chapters.push({
		name,
		attempts: []
	});
}
function report(attempt) {
	say(bold(attempt.what) + dim(`  ${attempt.about}`));
	say(green(attempt.answer));
	if (attempt.hash) link(attempt.hash);
	chapters.at(-1).attempts.push(attempt);
}
/** A call that must fail, with an error of the contract or of the network itself. */
async function blocked(what, about, wanted, call) {
	const error = await call().then(() => /* @__PURE__ */ new Error("it was accepted"), (reason) => reason);
	if (!(error instanceof Rejected)) throw new Error(`${what}: ${error.message}`);
	const found = error.code ? errorName(error.code) : error.message;
	expect(`${what}, ${found}`, found.includes(wanted), true);
	report({
		what,
		about,
		answer: error.code ? explainCode(error.code) : `The network itself refuses: \`${wanted}\`.`
	});
}
var network = new Network();
var engine = await loadEngine();
var deployment = await loadDeployment();
console.log(bold("\nAttacks on a schedule") + dim("  Stellar test network"));
var plot = filmPlot(await read("templates/film.xlsx"));
var saved = await createSession({
	network,
	engine,
	deployment
}, plot);
var { schedule, people, buyer, keeper, file } = openSession(network, saved);
var token = new Token(network, deployment.token.address);
var director = people[FILM.director];
var composer = people[FILM.composer];
await schedule.sign(people.filter((person) => person !== keeper), await sha256(file), keeper);
/** What each person has earned so far, in the order of the sheet. */
async function earned() {
	const accounts = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee]));
	return people.map(({ address }) => accounts.get(address).paid + accounts.get(address).held);
}
/** Has the money shared, checks what each person earns, and returns the transaction. */
async function share(what, wanted) {
	const before = await earned();
	const { hash } = await schedule.distribute(buyer);
	expect(what, (await earned()).map((now, i) => dollars(now - before[i])), wanted);
	return hash;
}
async function income(amount, wanted) {
	await token.transfer(buyer, schedule.address, amount * ONE);
	return share(`${dollars(amount * ONE).toLocaleString("en-US")} arrive`, wanted);
}
await income(18400n, [
	1840,
	14400,
	864,
	864,
	432
]);
say(`A film, five people, a signed file, 18,400 already shared: ${schedule.address}`);
var names = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee.name]));
function describe(verdict) {
	if (verdict.kind === "active") return `Accepted as version ${verdict.version}, without any other signature.`;
	if (verdict.kind === "waiting") {
		const { review, signed } = verdict.proposal;
		const missing = review.must_sign.filter((address) => !signed.includes(address));
		return `Not applied. Changed: ${review.changes.map(({ cell }) => cell).join(", ")}. Waits for ${missing.map((who) => names.get(who)).join(" and ")}.`;
	}
	const { refusal } = verdict;
	const where = refusal.cell ? ` in ${refusal.cell}` : "";
	return `Refused, \`${refusal.reason}\`${where}. ${reasonText(refusal)}`;
}
async function propose(what, about, wanted, dishonest) {
	if (!dishonest) throw new Error(`${what}: no file`);
	const { value, hash } = await schedule.propose(keeper, dishonest);
	expect(what, value.kind === "refused" ? value.refusal.reason : value.kind, wanted);
	report({
		what,
		about,
		answer: describe(value),
		hash
	});
}
/** What must happen to each ready-made trick of the page. */
var WANTED = {
	"Raise one share": "waiting",
	"Forge a result": "value_forged",
	"Set a trap for later": "waiting",
	"Swap an address": "waiting",
	"Hide a line": "hidden_row",
	"Two sheets in one file": "duplicate_part",
	"A result that moves": "changes_by_itself",
	"Promise too much": "pays_too_much",
	"A file that swells": "file_too_large"
};
chapter("The producer proposes a dishonest file");
for (const cheat of CHEATS.filter(({ name }) => name in WANTED)) await propose(cheat.name, cheat.about, WANTED[cheat.name], await commit(engine, cheat, file, loadCheat));
await propose("Read another workbook", "The file comes with a link to a second one, which nobody signed.", "linked_workbook", await loadCheat("another-workbook.xlsx"));
var named = (name) => CHEATS.find((cheat) => cheat.name === name);
var greedy = await commit(engine, named("Raise one share"), file, loadCheat);
var greedyHash = await sha256(greedy);
await schedule.propose(keeper, greedy);
var stranger = newSigner();
await network.fund(stranger.address);
/** Someone who says they are another person, with their own key. */
var impostor = (as, really) => ({
	address: as.address,
	signTransaction: really.signTransaction,
	signAuthEntry: really.signAuthEntry
});
chapter("Somebody calls the contract the wrong way");
await blocked("A stranger proposes a file", "They are not in the schedule.", "NotAParty", () => schedule.propose(stranger, greedy));
await blocked("The producer signs for the director", "The raise to 45% needs the director. The producer signs with their own key.", "Error(Auth, InvalidAction)", () => schedule.sign([impostor(director, keeper)], greedyHash, keeper));
await blocked("A stranger claims the composer's money", "432 are held for the composer.", "txBadAuth", () => schedule.claim(impostor(composer, stranger)));
await blocked("The director withdraws the producer's proposal", "Only its author can.", "NotTheProposer", () => schedule.cancel(director, greedyHash));
await blocked("The producer makes the contract start again", "With themselves as the owner of everything.", "Error(Context, InvalidAction)", () => network.invoke(Operation.invokeContractFunction({
	contract: schedule.address,
	function: "__constructor",
	args: [
		Address.fromString(keeper.address).toScVal(),
		Address.fromString(deployment.token.address).toScVal(),
		nativeToScVal("Mine")
	]
}), keeper));
chapter("Somebody tries to be paid twice, or to block the others");
var again = await schedule.distribute(buyer);
expect("shared again", again.value.length, 0);
report({
	what: "Share the same money twice",
	about: "`distribute` is called again, without a new income.",
	answer: "Nobody receives anything.",
	hash: again.hash
});
expect("claimed", dollars((await schedule.claim(composer)).value), 432);
await blocked("The composer claims twice", "They have just received their 432.", "NothingHeld", () => schedule.claim(composer));
var theirs = engine.edit(file, [{
	sheet: 0,
	row: 14,
	column: 3,
	text: "=ROUND(B20*0.3,2)"
}]);
var theirsHash = await sha256(theirs);
await schedule.propose(director, theirs);
var typo = named("Fix a typo");
var corrected = await commit(engine, typo, file, loadCheat);
await propose(typo.name, typo.about, "active", corrected);
expect("files still waiting", (await schedule.status()).waiting.length, 2);
/** Only the calculation of the composer changes, so nobody else has a say. */
async function composerWrites(due, others = []) {
	const changed = engine.edit(corrected, [...others, {
		sheet: 0,
		row: 16,
		column: 3,
		text: due
	}]);
	const { value } = await schedule.propose(composer, changed);
	expect("the line of the composer changed", value.kind, "active");
}
await composerWrites("=IF(AND(B4>168*168,B4<169*169),\"nothing\",B20-C14-C15)");
await blocked("Bring back an old proposal", "The director made it before the composer changed their own line.", "NoSuchProposal", () => schedule.sign([keeper], theirsHash, keeper));
var asset = new Asset(deployment.token.code, deployment.token.issuer);
await token.transfer(director, buyer.address, 864n * ONE);
await network.send([Operation.changeTrust({
	asset,
	limit: "0"
})], director);
var second = await income(10000n, [
	1e3,
	0,
	3600,
	3600,
	0
]);
var status = await schedule.status();
expect("held for the director", dollars(status.payees.find(({ address }) => address === director.address).held), 3600);
expect("paid", dollars(status.paid), 23e3);
report({
	what: "Close an account just before a payday",
	about: "The director refuses the currency, so that the transfer to them fails and stops the others.",
	answer: "The others are paid. The 3,600 of the director are held in their name.",
	hash: second
});
report({
	what: "Break the sheet for everyone",
	about: "The composer rewrites their own line, which needs no other signature. It gives a text between 28,224 and 28,561, where the contract had tried no amount.",
	answer: "The same payday: the composer gets nothing until they correct their line. The others are paid.",
	hash: second
});
var numbers = Array.from({ length: 300 }, (_, i) => ({
	sheet: 0,
	row: 30 + i,
	column: 6,
	text: `${i}`
}));
await composerWrites(`=B20-C14-C15${"+MEDIAN(IF(AND(B4>190*190,B4<200*200),F30:F329,0))*0".repeat(12)}`, numbers);
report({
	what: "A calculation that takes too long",
	about: "The same, with a line so long to calculate between 36,100 and 40,000 that nobody else would get a turn.",
	answer: "The contract gives up on this line. The others are paid.",
	hash: await income(10000n, [
		1e3,
		0,
		3600,
		3600,
		0
	])
});
await composerWrites("=B20-C14-C15");
await share("the composer, once their line is correct", [
	0,
	0,
	0,
	0,
	3600
]);
title("After all this");
expect("earned since the beginning", (await earned()).map(dollars), [
	3840,
	14400,
	8064,
	8064,
	4032
]);
var total = "Once the composer has corrected their line, each person has earned exactly what the first signed file gives for 38,400.";
say(green(total));
say(dim(`${EXPLORER}/contract/${schedule.address}`));
if (process.argv.includes("--save")) {
	const table = ({ name, attempts }) => [
		`## ${name}`,
		"",
		"| Attempt | What it is | Answer | |",
		"|---|---|---|---|",
		...attempts.map(({ what, about, answer, hash }) => {
			return `| **${what}** | ${about} | ${answer} | ${hash ? `[transaction](${EXPLORER}/tx/${hash})` : "not run"} |`;
		}),
		""
	];
	const text = [
		"# Attacks",
		"",
		"Written by `npm run attack -- --save`, which tries all this on the test network and stops if one of them works.",
		"",
		`The contract: [\`${schedule.address}\`](${EXPLORER}/contract/${schedule.address}). A film, five people, a signed file, 18,400 already shared.`,
		"",
		"A refused file is written on the ledger with its reason, so there is a transaction to open. \"Not run\" means that the network turned the call down before any ledger, so there is nothing to open.",
		"",
		...chapters.flatMap(table),
		`In the last three attempts, 20,000 more arrive. ${total}`,
		"",
		"A raise, a trap or another address is not forbidden: it waits, and the signed version keeps paying until the people concerned accept. The change of a note concerns nobody, so it needs no signature.",
		"",
		"Files damaged at random and real workbooks found on the internet are tried in the tests: see [AGENTS.md](../AGENTS.md).",
		""
	];
	await writeFile(new URL("docs/ATTACKS.md", root), text.join("\n"));
	say("Written in docs/ATTACKS.md");
}
export {};
