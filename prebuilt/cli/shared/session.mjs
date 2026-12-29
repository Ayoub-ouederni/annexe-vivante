import { D as Address, E as Operation, O as Asset, S as scValToNative, k as Keypair, l as KeypairSigner, x as nativeToScVal } from "./spec.mjs";
import { a as fromHex, i as PASSPHRASE, t as Schedule } from "./schedule.mjs";
// web/src/lib/amounts.ts
var DECIMALS = 7;
var ONE = 10n ** BigInt(DECIMALS);
/** `18400` units of a dollar as `18,400`, and `0.5` as `0.50`. Never rounded. */
function formatAmount(units) {
	const size = units < 0n ? -units : units;
	const whole = (size / ONE).toString().replace(/\B(?=(\d{3})+$)/g, ",");
	const cents = (size % ONE).toString().padStart(DECIMALS, "0").replace(/0+$/, "");
	return `${units < 0n ? "−" : ""}${whole}${cents && `.${cents.padEnd(2, "0")}`}`;
}
/** With its sign, for what someone wins or loses. */
function formatChange(units) {
	return units > 0n ? `+${formatAmount(units)}` : formatAmount(units);
}
// web/src/lib/engine.ts
var Engine = class Engine {
	exports;
	constructor(exports) {
		this.exports = exports;
	}
	static async load(wasm) {
		const { instance } = await WebAssembly.instantiate(wasm, {});
		return new Engine(instance.exports);
	}
	/** What the contract would read in a file, for the money it has received. */
	read(file, received = 0n) {
		return this.ask("read", file, `${received}`);
	}
	/** What each person must have received for some total. */
	dues(file, total) {
		const shares = this.ask("dues", file, `${total}`);
		return shares && shares.map((share) => ({
			...share,
			due: BigInt(share.due)
		}));
	}
	/** What a new version changes. `null` if one of the files is refused. */
	compare(before, after, total) {
		const found = this.ask("compare", before, after, `${total}`);
		if (!found) return null;
		const effects = found.effects.map((effect) => ({
			name: effect.name,
			address: effect.address,
			before: BigInt(effect.before),
			after: BigInt(effect.after)
		}));
		return {
			...found,
			effects
		};
	}
	/** Every step from the total to the amount of one line of the table. */
	explain(file, line, total) {
		return this.ask("explain", file, line, `${total}`);
	}
	/** The file with some cells changed and everything calculated again. `null` if it cannot be edited here. */
	edit(file, edits) {
		const clean = (text) => text.replace(/[\t\n\r]+/g, " ");
		const lines = edits.map((edit) => [
			edit.sheet,
			edit.row,
			edit.column,
			edit.forged ? "forged" : "typed",
			clean(edit.text)
		].join("	"));
		return this.call("edit", file, lines.join("\n"));
	}
	ask(name, ...values) {
		const answer = this.call(name, ...values);
		return answer && JSON.parse(new TextDecoder().decode(answer));
	}
	/** Copies the arguments into the engine, and the answer out of it. */
	call(name, ...values) {
		const { memory, reset, room } = this.exports;
		reset();
		const flat = [];
		for (const value of values) {
			if (typeof value === "number") {
				flat.push(value);
				continue;
			}
			const bytes = typeof value === "string" ? new TextEncoder().encode(value) : value;
			const start = room(bytes.length);
			new Uint8Array(memory.buffer, start, bytes.length).set(bytes);
			flat.push(start, bytes.length);
		}
		const run = this.exports[name];
		const answer = BigInt.asUintN(64, run(...flat));
		if (answer === 0n) return null;
		return new Uint8Array(memory.buffer, Number(answer >> 32n), Number(answer & 4294967295n)).slice();
	}
};
// web/src/lib/cells.ts
/** Where a cell is, from the name of its sheet and its own. */
function locate(grid, { sheet, cell }) {
	const match = /^([A-Z]{1,3})(\d+)$/.exec(cell);
	const index = grid.sheets.indexOf(sheet);
	if (!match || index < 0) return null;
	const column = [...match[1]].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0);
	return {
		sheet: index,
		row: Number(match[2]),
		column
	};
}
// web/src/lib/token.ts
var address = (text) => Address.fromString(text).toScVal();
var amount = (units) => nativeToScVal(units, { type: "i128" });
var Token = class {
	network;
	address;
	constructor(network, address) {
		this.network = network;
		this.address = address;
	}
	call(name, ...args) {
		return Operation.invokeContractFunction({
			contract: this.address,
			function: name,
			args
		});
	}
	/** An ordinary transfer. This is how money arrives in a schedule. */
	transfer(from, to, units) {
		return this.network.invoke(this.call("transfer", address(from.address), address(to), amount(units)), from);
	}
	async symbol() {
		return scValToNative(await this.network.read(this.call("symbol")));
	}
	/** What someone has. `null` if they never opened their account to this asset. */
	async balance(of) {
		return this.network.read(this.call("balance", address(of))).then(scValToNative, () => null);
	}
	/** Gives the right to create this asset to a contract, for good. */
	setAdministrator(by, to) {
		return this.network.invoke(this.call("set_admin", address(to)), by);
	}
};
/** Takes some of the demonstration asset. See contracts/faucet. */
function drip(network, faucet, to, units) {
	const args = [address(to.address), amount(units)];
	return network.invoke(Operation.invokeContractFunction({
		contract: faucet,
		function: "drip",
		args
	}), to);
}
// web/src/lib/session.ts
/** The people of templates/film.xlsx, in the order of its table. */
var ROLES = [
	"distributor",
	"investors",
	"producer",
	"director",
	"composer"
];
/** Who keeps the spreadsheet, and can propose a new one. */
var KEEPER = "producer";
/** Has no account in this currency yet, as often happens. Their share must wait for them. */
var NOT_READY = "composer";
/** What the buyer of the film has to spend. */
var POCKET = 200000n * ONE;
var signer = (key) => new KeypairSigner(key, PASSPHRASE);
/** Puts other addresses in the table of a schedule, one per line. */
function withAddresses(engine, file, addresses) {
	const { grid, schedule } = engine.read(file);
	if (!grid || !schedule) throw new Error("This file is not a schedule.");
	const edits = schedule.payees.map(({ addressAt }, i) => ({
		...locate(grid, addressAt),
		text: addresses[i]
	}));
	return engine.edit(file, edits);
}
/**
* Creates everything and proposes the first version. It then waits for the other signatures.
* `keep` receives what is needed to come back to this session later.
*/
async function createSession(world, title, report = () => {}) {
	const { network, engine, deployment, template } = world;
	const keys = ROLES.map(() => Keypair.random());
	const buyerKey = Keypair.random();
	const people = Object.fromEntries(ROLES.map((role, i) => [role, signer(keys[i])]));
	const buyer = signer(buyerKey);
	const keeper = people[KEEPER];
	const others = [buyer, ...ROLES.filter((role) => role !== KEEPER).map((role) => people[role])];
	const transactions = [];
	report("accounts");
	await network.fund(keeper.address);
	const asset = new Asset(deployment.token.code, deployment.token.issuer);
	const create = others.map(({ address }) => Operation.createAccount({
		destination: address,
		startingBalance: "50"
	}));
	const ready = [keeper, ...others].filter((person) => person !== people[NOT_READY]);
	const open = ready.map(({ address }) => Operation.changeTrust({
		asset,
		source: address
	}));
	const accounts = await network.send([...create, ...open], keeper, ready.slice(1));
	transactions.push({
		what: "Accounts created",
		hash: accounts.hash
	});
	report("contract");
	const [deployed] = await Promise.all([Schedule.deploy(network, keeper, {
		codeHash: fromHex(deployment.codeHash),
		owner: keeper.address,
		token: deployment.token.address,
		title
	}), drip(network, deployment.faucet, buyer, POCKET)]);
	const schedule = deployed.value;
	transactions.push({
		what: "Contract created",
		hash: deployed.hash
	});
	report("file");
	const file = withAddresses(engine, template, ROLES.map((role) => people[role].address));
	const proposed = await schedule.propose(keeper, file);
	transactions.push({
		what: "First version proposed by the producer",
		hash: proposed.hash
	});
	const saved = {
		title,
		buyer: buyerKey.secret(),
		people: keys.map((key) => key.secret()),
		schedule: schedule.address,
		transactions
	};
	return {
		session: {
			title,
			buyer,
			people,
			schedule,
			file,
			transactions
		},
		saved
	};
}
export { withAddresses as a, ONE as c, createSession as i, formatAmount as l, NOT_READY as n, Token as o, ROLES as r, Engine as s, KEEPER as t, formatChange as u };
