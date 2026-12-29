import { readFile, writeFile } from "node:fs/promises";
import { D as Address, E as Operation, O as Asset, k as Keypair, l as KeypairSigner } from "./shared/spec.mjs";
import { a as withAddresses, c as ONE, i as openSession, n as createSession, o as Token, r as filmPlot, s as Engine, t as FILM } from "./shared/session.mjs";
import { i as PASSPHRASE, l as toHex, r as Network, s as sha256 } from "./shared/schedule.mjs";
// scripts/deploy.ts
var root = new URL("../../", import.meta.url);
var read = async (path) => new Uint8Array(await readFile(new URL(path, root)));
var newSigner = () => new KeypairSigner(Keypair.random(), PASSPHRASE);
var network = new Network();
var deployer = newSigner();
var issuer = newSigner();
var transactions = [];
function done(what, receipt) {
	console.log(`${what.padEnd(58)} ${receipt.hash}`);
	return receipt;
}
function note(what, receipt) {
	transactions.push({
		what,
		hash: receipt.hash
	});
	return done(what, receipt);
}
await Promise.all([network.fund(deployer.address), network.fund(issuer.address)]);
var code = await read("prebuilt/schedule.wasm");
var faucetCode = await read("prebuilt/faucet.wasm");
done("Schedule code sent", await network.invoke(Operation.uploadContractWasm({ wasm: code }), deployer));
done("Faucet code sent", await network.invoke(Operation.uploadContractWasm({ wasm: faucetCode }), deployer));
var asset = new Asset("DEMOUSD", issuer.address);
var created = await network.invoke(Operation.createStellarAssetContract({ asset }), issuer);
done("Asset created", created);
var token = new Token(network, Address.fromScVal(created.value).toString());
var faucetCall = Operation.createCustomContract({
	address: Address.fromString(deployer.address),
	wasmHash: await sha256(faucetCode),
	constructorArgs: [Address.fromString(token.address).toScVal()],
	salt: crypto.getRandomValues(/* @__PURE__ */ new Uint8Array(32))
});
var faucet = done("Faucet created", await network.invoke(faucetCall, deployer));
var faucetAddress = Address.fromScVal(faucet.value).toString();
done("Asset given to the faucet", await token.setAdministrator(issuer, faucetAddress));
done("Issuer locked", await network.send([Operation.setOptions({ masterWeight: 0 })], issuer));
var deployment = {
	createdAt: (/* @__PURE__ */ new Date()).toISOString(),
	codeHash: toHex(await sha256(code)),
	token: {
		code: asset.getCode(),
		issuer: issuer.address,
		address: token.address
	},
	faucet: faucetAddress,
	example: {
		address: "",
		transactions
	}
};
var engine = await Engine.load(await read("prebuilt/engine.wasm"));
var plot = filmPlot(await read("templates/film.xlsx"));
var saved = await createSession({
	network,
	engine,
	deployment
}, plot, (step) => console.log(`Example: ${step}`));
var session = openSession(network, saved);
var { schedule, people, buyer, keeper } = session;
deployment.example.address = schedule.address;
session.transactions.forEach((one) => note(one.what, one));
var others = people.filter((person) => person !== keeper);
var addresses = people.map((person) => person.address);
note("First version signed by the four others", await schedule.sign(others, await sha256(session.file), keeper));
var pay = async (dollars) => {
	const amount = `${dollars.toLocaleString("en-US")} ${asset.getCode()}`;
	note(`${amount} arrive`, await token.transfer(buyer, schedule.address, dollars * ONE));
	return note(`${amount} shared`, await schedule.distribute(buyer));
};
var first = await pay(18400n);
await pay(10000n);
var forged = withForgedResult(session.file);
var refused = note("A forged result, refused", await schedule.propose(keeper, forged));
var greedy = withAddresses(engine, await read("templates/film-45-percent.xlsx"), addresses);
var waiting = note("A higher share for the producer, not signed", await schedule.propose(keeper, greedy));
function withForgedResult(file) {
	return engine.edit(file, [{
		sheet: 0,
		row: 14,
		column: 3,
		text: "1864",
		forged: true
	}]);
}
var status = await schedule.status();
var expect = (what, found, wanted) => {
	if (`${found}` !== `${wanted}`) throw new Error(`${what}: ${found} instead of ${wanted}`);
};
var dollars = (units) => Number(units) / Number(ONE);
expect("first payments", first.value.map((one) => dollars(one.amount)), [
	1840,
	14400,
	864,
	864,
	432
]);
expect("due", status.payees.map((one) => dollars(one.due)), [
	2840,
	14400,
	4464,
	4464,
	2232
]);
expect("held", status.payees[FILM.composer].held, 2232n * ONE);
expect("forged file", refused.value.kind === "refused" && refused.value.refusal.reason, "value_forged");
expect("greedy file", waiting.value.kind, "waiting");
done("Kept alive", await schedule.extend(buyer));
await writeFile(new URL("prebuilt/deployment.json", root), `${JSON.stringify(deployment, null, 2)}\n`);
console.log(`\nThe example: ${schedule.address}\nWritten in prebuilt/deployment.json`);
export {};
