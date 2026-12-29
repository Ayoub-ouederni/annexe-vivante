import { D as Address, E as Operation, O as Asset, S as scValToNative, k as Keypair, l as KeypairSigner, x as nativeToScVal } from "./lib-spec.mjs";
import { C as fromHex, D as ONE, S as fromBase64, T as toBase64, p as Schedule, v as PASSPHRASE } from "./lib-terminal.mjs";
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
/** The asset of the demonstration, without any value. See contracts/faucet. */
var demonstration = ({ token, faucet }) => ({
	asset: new Asset(token.code, token.issuer),
	address: token.address,
	fill: (network, buyer) => {
		const args = [address(buyer.address), amount(500000n * ONE)];
		return network.invoke(Operation.invokeContractFunction({
			contract: faucet,
			function: "drip",
			args
		}), buyer);
	}
});
var USDC = new Asset("USDC", "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5");
/** Circle's own test dollars, bought with test lumens on the exchange of the test network. */
var testDollars = {
	asset: USDC,
	address: "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA",
	fill: (network, buyer) => network.send([Operation.pathPaymentStrictReceive({
		sendAsset: Asset.native(),
		sendMax: "45",
		destination: buyer.address,
		destAsset: USDC,
		destAmount: "18.40"
	})], buyer)
};
// web/src/lib/session.ts
/** The people of templates/film.xlsx, in the order of its table. */
var FILM = {
	distributor: 0,
	investors: 1,
	producer: 2,
	director: 3,
	composer: 4
};
var filmPlot = (file) => ({
	title: "The Long Shore",
	file,
	keeper: FILM.producer,
	notReady: FILM.composer
});
/** A transaction holds 20 signatures at most. */
var ACCOUNTS_AT_ONCE = 15;
var signer = (secret) => new KeypairSigner(Keypair.fromSecret(secret), PASSPHRASE);
/** Puts other addresses in the table of a schedule, one per line. `null` if the file is refused. */
function withAddresses(engine, file, addresses) {
	const { grid, schedule } = engine.read(file);
	if (!grid || !schedule) return null;
	const edits = schedule.payees.map(({ addressAt }, i) => ({
		...locate(grid, addressAt),
		text: addresses[i]
	}));
	return engine.edit(file, edits);
}
/** Creates everything and proposes the first version. It then waits for the other signatures. */
async function createSession(world, plot, report = () => {}) {
	const { network, engine, deployment, currency = demonstration(deployment) } = world;
	const lines = engine.read(plot.file).schedule?.payees;
	if (!lines) throw new Error("This file is not a schedule.");
	const secrets = new Map(lines.map(({ address }) => [address, Keypair.random().secret()]));
	const people = lines.map(({ address }) => secrets.get(address));
	const buyerSecret = Keypair.random().secret();
	const keeper = signer(people[plot.keeper]);
	const buyer = signer(buyerSecret);
	const notReady = plot.notReady === void 0 ? void 0 : signer(people[plot.notReady]);
	const others = [buyer, ...[...secrets.values()].map(signer)].filter(({ address }) => address !== keeper.address);
	const file = withAddresses(engine, plot.file, people.map((secret) => signer(secret).address));
	if (!file) throw new Error("This file cannot be edited here.");
	const { refused } = engine.read(file);
	if (refused) throw new Error(`This file cannot be used here: ${refused.reason}.`);
	const transactions = [];
	report("accounts");
	await network.fund(keeper.address);
	const openTo = ({ address }) => Operation.changeTrust({
		asset: currency.asset,
		source: address
	});
	for (let at = 0; at < others.length; at += ACCOUNTS_AT_ONCE) {
		const group = others.slice(at, at + ACCOUNTS_AT_ONCE);
		const ready = group.filter(({ address }) => address !== notReady?.address);
		const operations = [
			...group.map(({ address }) => Operation.createAccount({
				destination: address,
				startingBalance: "50"
			})),
			...ready.map(openTo),
			...at === 0 ? [openTo(keeper)] : []
		];
		const { hash } = await network.send(operations, keeper, ready);
		transactions.push({
			what: "Test accounts created",
			hash
		});
	}
	report("contract");
	const [deployed] = await Promise.all([Schedule.deploy(network, keeper, {
		codeHash: fromHex(deployment.codeHash),
		owner: keeper.address,
		token: currency.address,
		title: plot.title
	}), currency.fill(network, buyer)]);
	transactions.push({
		what: "Contract created",
		hash: deployed.hash
	});
	report("file");
	const proposed = await deployed.value.propose(keeper, file);
	if (proposed.value.kind === "refused") throw new Error(`The contract refuses this file: ${proposed.value.refusal.reason}.`);
	transactions.push({
		what: "First version proposed",
		hash: proposed.hash
	});
	return {
		title: plot.title,
		buyer: buyerSecret,
		people,
		keeper: plot.keeper,
		notReady: plot.notReady,
		schedule: deployed.value.address,
		file: toBase64(file),
		transactions
	};
}
function openSession(network, saved) {
	const people = saved.people.map(signer);
	return {
		title: saved.title,
		buyer: signer(saved.buyer),
		people,
		keeper: people[saved.keeper],
		notReady: saved.notReady === void 0 ? void 0 : people[saved.notReady],
		schedule: new Schedule(network, saved.schedule),
		file: fromBase64(saved.file),
		transactions: saved.transactions
	};
}
export { withAddresses as a, locate as c, openSession as i, createSession as n, Token as o, filmPlot as r, testDollars as s, FILM as t };
