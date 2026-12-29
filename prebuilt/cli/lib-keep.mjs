import { C as Contract, D as Address, F as LedgerKeyContractData, I as ContractDataDurability, L as ScVal, N as LedgerKey, P as LedgerKeyContractCode } from "./lib-spec.mjs";
import { C as fromHex, c as read, p as Schedule, w as sha256 } from "./lib-terminal.mjs";
// scripts/keep.ts
var codeKey = (hash) => LedgerKey.contractCode(new LedgerKeyContractCode({ hash }));
var contractKey = (address) => new Contract(address).getFootprint();
var balanceKey = (token, of) => LedgerKey.contractData(new LedgerKeyContractData({
	contract: Address.fromString(token).toScAddress(),
	key: ScVal.scvVec([ScVal.scvSymbol("Balance"), Address.fromString(of).toScVal()]),
	durability: ContractDataDurability.persistent
}));
/** The code of the schedules, the faucet, the asset and the example with all its data. */
async function keepAlive(network, deployment, by) {
	const { codeHash, faucet, token, example } = deployment;
	const faucetHash = await sha256(await read("prebuilt/faucet.wasm"));
	await network.keep([codeKey(fromHex(codeHash))], by);
	await network.keep([
		codeKey(faucetHash),
		contractKey(faucet),
		contractKey(token.address),
		balanceKey(token.address, example.address)
	], by);
	await new Schedule(network, example.address).extend(by);
}
export { keepAlive as t };
