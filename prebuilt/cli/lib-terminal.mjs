import { D as Address, E as Operation, N as LedgerKey, T as Account, b as TransactionBuilder, c as Ok, g as RpcServer, k as Keypair, l as KeypairSigner, m as authorizeEntry, t as Spec, v as assembleTransaction, w as SorobanDataBuilder, y as Api, z as LedgerKeyAccount } from "./lib-spec.mjs";
import { readFile } from "node:fs/promises";
// \0rolldown/runtime.js
var __defProp = Object.defineProperty;
var __exportAll = (all, flags) => {
	let target = Object.setPrototypeOf({}, null);
	for (var name in all) __defProp(target, name, {
		get: all[name],
		enumerable: true
	});
	if (!(flags & 1)) __defProp(target, Symbol.toStringTag, { value: "Module" });
	return flags & 2 ? target : Object.preventExtensions(target);
};
// node_modules/@stellar/stellar-sdk/lib/esm/base/network.js
var Networks = /* @__PURE__ */ ((Networks2) => {
	Networks2["PUBLIC"] = "Public Global Stellar Network ; September 2015";
	Networks2["TESTNET"] = "Test SDF Network ; September 2015";
	Networks2["FUTURENET"] = "Test SDF Future Network ; October 2022";
	Networks2["SANDBOX"] = "Local Sandbox Stellar Network ; September 2022";
	Networks2["STANDALONE"] = "Standalone Network ; February 2017";
	return Networks2;
})(Networks || {});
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
// web/src/lib/bytes.ts
function toHex(bytes) {
	return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}
function fromHex(text) {
	return Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
}
function fromBase64(text) {
	return Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
}
function toBase64(bytes) {
	let text = "";
	for (const byte of bytes) text += String.fromCharCode(byte);
	return btoa(text);
}
function join(parts) {
	const whole = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
	let at = 0;
	for (const part of parts) {
		whole.set(part, at);
		at += part.length;
	}
	return whole;
}
async function sha256(bytes) {
	return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}
// web/src/lib/network.ts
var PASSPHRASE = Networks.TESTNET;
var EXPLORER = "https://stellar.expert/explorer/testnet";
var RPC = "https://soroban-testnet.stellar.org";
/** The second one must accept questions from a web page, which not all of them do. */
var SERVERS = [RPC, "https://rpc.ankr.com/stellar_testnet_soroban"];
var FRIENDBOT = "https://friendbot.stellar.org";
/** In milliseconds: a server that says nothing for longer is left for the other one. */
var PATIENCE = 15e3;
/** Above the smallest fee, so that a busy test network does not leave us out. */
var FEE = `10000`;
/** How long a signature on a call stays valid: about an hour. */
var SIGNATURE_LEDGERS = 720;
/** In ledgers: the longest life of an entry, about six months. It must be even. */
var LONGEST_LIFE = 3110398;
/** Signatures cost a little more than the simulation says. */
var LEEWAY = { cpuInstructions: 1e6 };
/** Anybody can ask a question: this account does not exist. */
var NOBODY = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
/** Somebody new, whose key lives only in memory. */
var newSigner = () => new KeypairSigner(Keypair.random(), PASSPHRASE);
/** The network answered, and the answer is no. */
var Rejected = class Rejected extends Error {
	code;
	constructor(message, 
	/** The number of the error in the contract, if it comes from one. */
	code) {
		super(message);
		this.code = code;
		this.name = "Rejected";
	}
	static from(details) {
		const code = /Error\(Contract, #(\d+)\)/.exec(details)?.[1];
		return new Rejected(details.split("\n")[0], code ? Number(code) : void 0);
	}
};
/** The transaction is on the ledger, but it did nothing. */
var Failed = class extends Rejected {
	hash;
	constructor(hash) {
		super("Someone else did something at the same moment. Try again.");
		this.hash = hash;
	}
};
/** The network does not answer at all. */
var Unreachable = class extends Error {
	constructor() {
		super("The Stellar test network does not answer.");
		this.name = "Unreachable";
	}
};
var wait = (seconds) => new Promise((resolve) => setTimeout(resolve, seconds * 1e3));
var Network = class {
	servers = SERVERS.map((url) => new RpcServer(url, { timeout: PATIENCE }));
	/** The ledger of our last transaction. */
	seen = 0;
	/** Asks the main server, then the other one if it does not answer. */
	async ask(question) {
		for (let attempt = 0; attempt < 4; attempt++) try {
			return await question(this.servers[0]);
		} catch (error) {
			if (!isSilence(error)) throw error;
			this.servers.push(this.servers.shift());
			await wait(attempt / 2);
		}
		throw new Unreachable();
	}
	/** The same, from a server that knows our last transaction: some are a few seconds late. */
	async askLatest(question) {
		for (let second = 0; second < 30; second++) {
			const answer = await this.ask(question);
			if (answer.latestLedger >= this.seen) return answer;
			await wait(1);
		}
		throw new Unreachable();
	}
	/** An account, ready to send its next transaction. `null` if it does not exist. */
	async account(address) {
		const accountId = Keypair.fromPublicKey(address).xdrPublicKey();
		const key = LedgerKey.account(new LedgerKeyAccount({ accountId }));
		const [entry] = (await this.askLatest((server) => server.getLedgerEntries(key))).entries;
		return entry?.val.type === "account" ? new Account(address, `${entry.val.account.seqNum}`) : null;
	}
	/**
	* What some contracts wrote on the ledger after `cursor`, or for as long as the network
	* remembers, which is about a week.
	*/
	async events(filters, cursor) {
		const events = [];
		let startLedger = cursor ? 0 : (await this.ask((server) => server.getHealth())).oldestLedger + 100;
		for (;;) {
			const page = await this.ask((server) => server.getEvents(cursor ? {
				filters,
				cursor
			} : {
				filters,
				startLedger
			}));
			events.push(...page.events);
			cursor = page.cursor;
			if (Number(BigInt(cursor.split("-")[0]) >> 32n) >= page.latestLedger) return {
				events,
				cursor
			};
		}
	}
	/** Runs a call without writing anything, and returns its answer. */
	async read(call) {
		const transaction = new TransactionBuilder(new Account(NOBODY, "0"), {
			fee: FEE,
			networkPassphrase: PASSPHRASE
		}).addOperation(call).setTimeout(60).build();
		return (await this.simulate(transaction)).result.retval;
	}
	/**
	* Runs one call of a contract. `source` pays the fee. `others` sign their own part of the
	* call when the contract asks for it.
	*
	* A transaction announces what it reads and writes. When two people act in the same five
	* seconds, the second one meets a contract that has changed, and fails. It is then prepared again.
	*/
	async invoke(call, source, others = []) {
		try {
			return await this.invokeOnce(call, source, others);
		} catch (error) {
			if (!(error instanceof Failed)) throw error;
			console.info(`Transaction ${error.hash} failed. Once more.`);
			return this.invokeOnce(call, source, others);
		}
	}
	async invokeOnce(call, source, others) {
		let transaction = await this.build([call], source.address);
		let simulation = await this.simulate(transaction);
		const wanted = (simulation.result?.auth ?? []).map(signerOf);
		if (wanted.some((address) => address)) {
			const until = simulation.latestLedger + SIGNATURE_LEDGERS;
			const auth = await Promise.all(simulation.result.auth.map((entry, i) => {
				if (!wanted[i]) return entry;
				const signer = others.find((other) => other.address === wanted[i]);
				if (!signer?.signAuthEntry) throw new Rejected(`${wanted[i]} must sign too.`);
				return signEntry(entry, signer, until);
			}));
			const { func } = transaction.operations[0];
			const signed = Operation.invokeHostFunction({
				func,
				auth
			});
			transaction = await this.build([signed], source.address);
			simulation = await this.simulate(transaction);
		}
		return this.submit(assembleTransaction(transaction, simulation).build(), [source]);
	}
	/** Sends ordinary operations, which need no simulation. */
	async send(operations, source, others = []) {
		return this.submit(await this.build(operations, source.address), [source, ...others]);
	}
	/**
	* Keeps some entries of the ledger for as long as the network allows, about six months.
	* In two steps, because the rent of a large contract for so long is over the largest fee a
	* transaction can pay.
	*/
	async keep(keys, source) {
		for (const extendTo of [LONGEST_LIFE / 2, LONGEST_LIFE]) {
			const extension = Operation.extendFootprintTtl({ extendTo });
			const footprint = new SorobanDataBuilder().setReadOnly(keys).build();
			const transaction = await this.build([extension], source.address, footprint);
			const simulation = await this.simulate(transaction);
			await this.submit(assembleTransaction(transaction, simulation).build(), [source]);
		}
	}
	/** Creates an account with 10,000 test lumens. */
	async fund(address) {
		for (let attempt = 0; attempt < 3; attempt++) {
			await fetch(`${FRIENDBOT}?addr=${address}`).catch(() => null);
			for (let second = 0; second < 5; second++) {
				if (await this.exists(address)) return;
				await wait(1);
			}
		}
		throw new Unreachable();
	}
	async exists(address) {
		return await this.account(address) !== null;
	}
	async build(operations, source, footprint) {
		const account = await this.account(source);
		if (!account) throw new Rejected("This account does not exist on the test network yet.");
		const builder = new TransactionBuilder(account, {
			fee: FEE,
			networkPassphrase: PASSPHRASE
		});
		operations.forEach((operation) => builder.addOperation(operation));
		if (footprint) builder.setSorobanData(footprint);
		return builder.setTimeout(120).build();
	}
	async simulate(transaction) {
		const simulation = await this.askLatest((server) => server.simulateTransaction(transaction, LEEWAY));
		if (Api.isSimulationError(simulation)) throw Rejected.from(simulation.error);
		if (Api.isSimulationRestore(simulation)) throw new Rejected("This schedule was archived by the network. Anyone can restore it with stellar-cli.");
		return simulation;
	}
	async submit(transaction, signers) {
		let envelope = transaction.toXdr();
		for (const signer of signers) {
			const options = {
				networkPassphrase: PASSPHRASE,
				address: signer.address
			};
			const { signedTxXdr, error } = await signer.signTransaction(envelope, options);
			if (error) throw new Rejected(error.message);
			envelope = signedTxXdr;
		}
		const signed = TransactionBuilder.fromXdr(envelope, PASSPHRASE);
		for (let attempt = 0;; attempt++) {
			const sent = await this.ask((server) => server.sendTransaction(signed));
			if (sent.status === "PENDING" || sent.status === "DUPLICATE") break;
			if (sent.status === "ERROR" || attempt === 5) throw new Rejected(`The network refused the transaction: ${sent.errorResult?.result.type ?? sent.status}`);
			await wait(2);
		}
		return this.confirm(toHex(signed.hash()));
	}
	/** A transaction is final as soon as it is in a ledger, about five seconds later. */
	async confirm(hash) {
		for (let second = 0; second < 90; second++) {
			const found = await this.ask((server) => server.getTransaction(hash));
			if (found.status === Api.GetTransactionStatus.SUCCESS) {
				this.seen = Math.max(this.seen, found.ledger);
				return {
					hash,
					value: found.returnValue
				};
			}
			if (found.status === Api.GetTransactionStatus.FAILED) {
				this.seen = Math.max(this.seen, found.ledger);
				throw new Failed(hash);
			}
			await wait(1);
		}
		throw new Unreachable();
	}
};
/** Who must sign this part of a call. `null` when the signature of the transaction is enough. */
function signerOf({ credentials }) {
	if (credentials.type === "sorobanCredentialsAddress") return addressOf(credentials.address);
	if (credentials.type === "sorobanCredentialsAddressV2") return addressOf(credentials.addressV2);
	return null;
}
var addressOf = (credentials) => Address.fromScAddress(credentials.address).toString();
function signEntry(entry, signer, until) {
	const sign = async (preimage) => {
		const options = {
			networkPassphrase: PASSPHRASE,
			address: signer.address
		};
		const answer = await signer.signAuthEntry(preimage.toXdr("base64"), options);
		if (answer.error) throw new Rejected(answer.error.message);
		return {
			signature: fromBase64(answer.signedAuthEntry),
			publicKey: answer.signerAddress ?? signer.address
		};
	};
	return authorizeEntry(entry, sign, until, PASSPHRASE);
}
/** No answer, or a server in trouble. Other errors are answers. */
function isSilence(error) {
	if (!(error instanceof Error)) return /retry later/.test(error?.message ?? "");
	const status = error.response?.status;
	if (status) return status === 429 || status >= 500;
	return error instanceof TypeError || /timeout|network|fetch|load failed|cancel/i.test(error.message);
}
// web/src/lib/schedule.ts
var spec = new Spec(/*#__PURE__*/ JSON.parse("[\"AAAAAAAAAEpBIHBhcnQgb2YgYSBzdG9yZWQgZmlsZSwgYnkgaXRzIFNIQS0yNTYuIGBmaWxlX3BhcnRzYCBsaXN0cyB0aGVtIGluIG9yZGVyLgAAAAAABHBhcnQAAAABAAAAAAAAAARoYXNoAAAD7gAAACAAAAABAAAD6AAAAA4=\",\"AAAAAAAAAJpTaWducyBhIHdhaXRpbmcgdmVyc2lvbiwgYnkgdGhlIFNIQS0yNTYgb2YgaXRzIGZpbGUuIFNldmVyYWwgcGVvcGxlIGNhbiBzaWduIGluIHRoZQpzYW1lIHRyYW5zYWN0aW9uLiBUaGUgbGFzdCBtaXNzaW5nIHNpZ25hdHVyZSBtYWtlcyB0aGUgdmVyc2lvbiBhY3RpdmUuAAAAAAAEc2lnbgAAAAIAAAAAAAAABnBlb3BsZQAAAAAD6gAAABMAAAAAAAAACWZpbGVfaGFzaAAAAAAAA+4AAAAgAAAAAQAAA+kAAAfQAAAAB1ZlcmRpY3QAAAAH0AAAAAVFcnJvcgAAAA==\",\"AAAAAAAAADBUaGUgdmVyZGljdCBvbiBhIGZpbGUsIHdpdGhvdXQga2VlcGluZyBhbnl0aGluZy4AAAAFY2hlY2sAAAAAAAABAAAAAAAAAARmaWxlAAAADgAAAAEAAAfQAAAAB1ZlcmRpY3QA\",\"AAAAAAAAAFRDb2xsZWN0cyB3aGF0IGNvdWxkIG5vdCBiZSBkZWxpdmVyZWQgdG8gYHBlcnNvbmAsIG9wZW5pbmcgdGhlaXIgdHJ1c3RsaW5lIGlmIG5lZWRlZC4AAAAFY2xhaW0AAAAAAAABAAAAAAAAAAZwZXJzb24AAAAAABMAAAABAAAD6QAAAAsAAAfQAAAABUVycm9yAAAA\",\"AAAAAAAAABxXaXRoZHJhd3MgYSB3YWl0aW5nIHZlcnNpb24uAAAABmNhbmNlbAAAAAAAAgAAAAAAAAAEZnJvbQAAABMAAAAAAAAACWZpbGVfaGFzaAAAAAAAA+4AAAAgAAAAAQAAA+kAAAACAAAH0AAAAAVFcnJvcgAAAA==\",\"AAAAAAAAAEhLZWVwcyB0aGUgY29udHJhY3QgYW5kIGl0cyBkYXRhIGFsaXZlIGZvciBhcyBsb25nIGFzIHRoZSBuZXR3b3JrIGFsbG93cy4AAAAGZXh0ZW5kAAAAAAAAAAAAAA==\",\"AAAAAAAAACxXaGVyZSB0aGUgbW9uZXkgaXMgYW5kIHdoYXQgZXZlcnlvbmUgaXMgZHVlLgAAAAZzdGF0dXMAAAAAAAAAAAABAAAH0AAAAAZTdGF0dXMAAA==\",\"AAAAAAAAAFNXaGF0IHdhcyBwYWlkIHRvIHNvbWVvbmUgYW5kIHdoYXQgaXMgaGVsZCBmb3IgdGhlbSwgZXZlbiBpZiB0aGV5IGxlZnQgdGhlIHNjaGVkdWxlLgAAAAAHYWNjb3VudAAAAAABAAAAAAAAAAZwZXJzb24AAAAAABMAAAABAAAD7QAAAAIAAAALAAAACw==\",\"AAAAAAAAAHhXaGF0IGEgdmVyc2lvbiBnaXZlcyB0byBlYWNoIHBlcnNvbiBmb3Igc29tZSB0b3RhbCBpbmNvbWU6IGEgd2FpdGluZyBvbmUsIGJ5IHRoZQpTSEEtMjU2IG9mIGl0cyBmaWxlLCBvciB0aGUgYWN0aXZlIG9uZS4AAAAHcHJldmlldwAAAAACAAAAAAAAAAlmaWxlX2hhc2gAAAAAAAPoAAAD7gAAACAAAAAAAAAABXRvdGFsAAAAAAAACwAAAAEAAAPpAAAD6gAAB9AAAAAFU2hhcmUAAAAAAAfQAAAABUVycm9yAAAA\",\"AAAAAAAAAUpSZWFkcyBhIGZpbGUgYW5kIHNheXMgd2hldGhlciBpdCBjYW4gYmVjb21lIHRoZSBuZXh0IHZlcnNpb24uIFRoZSBzaWduYXR1cmUgb2YgYGZyb21gCmNvdmVycyB0aGUgU0hBLTI1NiBvZiB0aGUgZmlsZSwgYW5kIGNvdW50cyBpZiB0aGV5IGFyZSBhbW9uZyB0aG9zZSB3aG8gbXVzdCBzaWduLgoKQSBmaWxlIHRoYXQgYnJlYWtzIGEgcnVsZSBpcyByZWZ1c2VkIHdpdGggdGhlIG5hbWUgb2YgdGhlIHJ1bGUgYW5kIG9mIHRoZSBjZWxsLiBUaGF0CmlzIGFuIGFuc3dlciwgbm90IGFuIGVycm9yLCBzbyB0aGF0IHRoZSByZWZ1c2FsIHN0YXlzIHdyaXR0ZW4gb24gdGhlIGxlZGdlci4AAAAAAAdwcm9wb3NlAAAAAAIAAAAAAAAABGZyb20AAAATAAAAAAAAAARmaWxlAAAADgAAAAEAAAPpAAAH0AAAAAdWZXJkaWN0AAAAB9AAAAAFRXJyb3IAAAA=\",\"AAAAAAAAACBBIHZlcnNpb24gdGhhdCBpcyBvciB3YXMgYWN0aXZlLgAAAAd2ZXJzaW9uAAAAAAEAAAAAAAAABm51bWJlcgAAAAAABAAAAAEAAAPoAAAH0AAAAAdWZXJzaW9uAA==\",\"AAAAAAAAAAAAAAAIcHJvcG9zYWwAAAABAAAAAAAAAAlmaWxlX2hhc2gAAAAAAAPuAAAAIAAAAAEAAAPoAAAH0AAAAAhQcm9wb3NhbA==\",\"AAAAAAAAAI1TdG9yZXMgb25lIHBhcnQgb2YgYSBmaWxlIHRvbyBsYXJnZSBmb3IgYSBzaW5nbGUgdHJhbnNhY3Rpb24sIGFuZCByZXR1cm5zIGl0cwpTSEEtMjU2LiBBIHBhcnQgY2FuIGJlIHVwIHRvIDYwLDAwMCBieXRlcyBhbmQgY2FuIG5ldmVyIGNoYW5nZS4AAAAAAAAIcHV0X3BhcnQAAAABAAAAAAAAAARwYXJ0AAAADgAAAAEAAAPpAAAD7gAAACAAAAfQAAAABUVycm9yAAAA\",\"AAAAAAAAAEhQYXlzIGV2ZXJ5b25lIHdoYXQgdGhlIGFjdGl2ZSB2ZXJzaW9uIG93ZXMgdGhlbSBub3cuIEFueW9uZSBjYW4gY2FsbCBpdC4AAAAKZGlzdHJpYnV0ZQAAAAAAAAAAAAEAAAPpAAAD6gAAB9AAAAAHUGF5bWVudAAAAAfQAAAABUVycm9yAAAA\",\"AAAAAAAAAFRgb3duZXJgIG1heSBwcm9wb3NlIHZlcnNpb25zLCBzdGFydGluZyB3aXRoIHRoZSBmaXJzdCBvbmUuIFRoZXkgaGF2ZSBubyBvdGhlciBwb3dlci4AAAANX19jb25zdHJ1Y3RvcgAAAAAAAAMAAAAAAAAABW93bmVyAAAAAAAAEwAAAAAAAAAFdG9rZW4AAAAAAAATAAAAAAAAAAV0aXRsZQAAAAAAABAAAAABAAAD6QAAAAIAAAfQAAAABUVycm9yAAAA\",\"AAAAAAAAADJUaGUgc2FtZSBhcyBgcHJvcG9zZWAsIGZvciBhIGZpbGUgc3RvcmVkIGluIHBhcnRzLgAAAAAADXByb3Bvc2VfcGFydHMAAAAAAAADAAAAAAAAAARmcm9tAAAAEwAAAAAAAAAJZmlsZV9oYXNoAAAAAAAD7gAAACAAAAAAAAAABXBhcnRzAAAAAAAD6gAAA+4AAAAgAAAAAQAAA+kAAAfQAAAAB1ZlcmRpY3QAAAAH0AAAAAVFcnJvcgAAAA==\",\"AAAABQAAAAAAAAAAAAAABEhlbGQAAAABAAAABGhlbGQAAAACAAAAAAAAAAJ0bwAAAAAAEwAAAAEAAAAAAAAABmFtb3VudAAAAAAACwAAAAAAAAAC\",\"AAAABAAAAHdNaXN0YWtlcyBpbiB0aGUgd2F5IHRoZSBjb250cmFjdCBpcyBjYWxsZWQuIEEgYmFkIGZpbGUgaXMgbm90IG9uZSBvZiB0aGVtOiBpdCBnZXRzIGEKW2BSZWZ1c2FsYF0sIHdoaWNoIG5hbWVzIHRoZSBjZWxsLgAAAAAAAAAABUVycm9yAAAAAAAAFQAAADlUaGUgdG9rZW4gZG9lcyBub3QgaGF2ZSA3IGRlY2ltYWxzLCBhcyBTdGVsbGFyIGFzc2V0cyBkby4AAAAAAAARVG9rZW5Ob3RTdXBwb3J0ZWQAAAAAAAABAAAAMVRoZSB0aXRsZSBpcyBlbXB0eSBvciBsb25nZXIgdGhhbiAxMDAgY2hhcmFjdGVycy4AAAAAAAAIQmFkVGl0bGUAAAACAAAAQE9ubHkgdGhlIG93bmVyIGFuZCB0aGUgcGF5ZWVzIG9mIHRoZSBhY3RpdmUgdmVyc2lvbiBtYXkgcHJvcG9zZS4AAAAJTm90QVBhcnR5AAAAAAAAAwAAAChUaGlzIGZpbGUgaXMgYWxyZWFkeSB0aGUgYWN0aXZlIHZlcnNpb24uAAAADUFscmVhZHlBY3RpdmUAAAAAAAAEAAAAPVRoaXMgZmlsZSBpcyBhbHJlYWR5IHdhaXRpbmcgZm9yIHNpZ25hdHVyZXMuIFNpZ24gaXQgaW5zdGVhZC4AAAAAAAAPQWxyZWFkeVByb3Bvc2VkAAAAAAUAAABcVGhpcyBmaWxlIGlzIG5vdCB3YWl0aW5nIGZvciBzaWduYXR1cmVzOiBpdCB3YXMgd2l0aGRyYXduLCByZXBsYWNlZCwgb3IgYW5vdGhlciB2ZXJzaW9uIHdvbi4AAAAOTm9TdWNoUHJvcG9zYWwAAAAAAAYAAAAmVGhlIHByb3Bvc2FsIHdhaXRlZCBtb3JlIHRoYW4gMzAgZGF5cy4AAAAAAA9Qcm9wb3NhbEV4cGlyZWQAAAAABwAAAEVUaGlzIHBlcnNvbidzIGNhbGN1bGF0aW9uIGRvZXMgbm90IGNoYW5nZTogdGhleSBoYXZlIG5vdGhpbmcgdG8gc2lnbi4AAAAAAAANTm90aGluZ1RvU2lnbgAAAAAAAAgAAAAAAAAADUFscmVhZHlTaWduZWQAAAAAAAAJAAAANU9ubHkgdGhlIHBlcnNvbiB3aG8gcHJvcG9zZWQgYSB2ZXJzaW9uIG1heSBjYW5jZWwgaXQuAAAAAAAADk5vdFRoZVByb3Bvc2VyAAAAAAAKAAAAJk5vIHZlcnNpb24gaGFzIGFsbCBpdHMgc2lnbmF0dXJlcyB5ZXQuAAAAAAAMTm90QWN0aXZlWWV0AAAACwAAACBOb3RoaW5nIGlzIGhlbGQgZm9yIHRoaXMgcGVyc29uLgAAAAtOb3RoaW5nSGVsZAAAAAAMAAAAQVRoZSBtb25leSBzdGlsbCBjYW5ub3QgcmVhY2ggdGhpcyBwZXJzb24uIEl0IHN0YXlzIGluIHRoZWlyIG5hbWUuAAAAAAAAE1N0aWxsTm90RGVsaXZlcmFibGUAAAAADQAAADZBIHBhcnQgb2YgYSBmaWxlIG11c3QgaG9sZCBiZXR3ZWVuIDEgYW5kIDYwLDAwMCBieXRlcy4AAAAAAAdCYWRQYXJ0AAAAAA4AAAApVGhpcyBwYXJ0IHdhcyBuZXZlciBzZW50IHRvIHRoZSBjb250cmFjdC4AAAAAAAALUGFydE1pc3NpbmcAAAAADwAAAC5UaGUgcGFydHMgZG8gbm90IGFkZCB1cCB0byB0aGUgYW5ub3VuY2VkIGZpbGUuAAAAAAAMSGFzaE1pc21hdGNoAAAAEAAAADxGb3IgdGhlIG1vbmV5IHJlY2VpdmVkIHNvIGZhciwgYSBkdWUgYW1vdW50IGlzIG5vdCBhIG51bWJlci4AAAANRHVlTm90QU51bWJlcgAAAAAAABEAAAA4Rm9yIHRoZSBtb25leSByZWNlaXZlZCBzbyBmYXIsIGEgZHVlIGFtb3VudCBpcyBuZWdhdGl2ZS4AAAALRHVlTmVnYXRpdmUAAAAAEgAAAEdGb3IgdGhlIG1vbmV5IHJlY2VpdmVkIHNvIGZhciwgdGhlIGxpbmVzIGFkZCB1cCB0byBtb3JlIHRoYW4gdGhlIHRvdGFsLgAAAAALUGF5c1Rvb011Y2gAAAAAEwAAAD5Gb3IgdGhlIG1vbmV5IHJlY2VpdmVkIHNvIGZhciwgdGhlIGNhbGN1bGF0aW9uIGNhbm5vdCBiZSBkb25lLgAAAAAAEENhbGN1bGF0aW9uU3R1Y2sAAAAUAAAAWUFib3ZlIDUwLDAwMCBieXRlcywgYSBmaWxlIGlzIHN0b3JlZCB3aXRoIGBwdXRfcGFydGAsIHRoZW4gcHJvcG9zZWQgd2l0aCBgcHJvcG9zZV9wYXJ0c2AuAAAAAAAAC1NlbmRJblBhcnRzAAAAABU=\",\"AAAAAQAAAAAAAAAAAAAABVBheWVlAAAAAAAABQAAAAAAAAAHYWRkcmVzcwAAAAATAAAAAAAAAANkdWUAAAAACwAAAAAAAAAEaGVsZAAAAAsAAAAAAAAABG5hbWUAAAAQAAAAAAAAAARwYWlkAAAACw==\",\"AAAAAQAAAAAAAAAAAAAABVNoYXJlAAAAAAAAAwAAAAAAAAAHYWRkcmVzcwAAAAATAAAAAAAAAANkdWUAAAAACwAAAAAAAAAEbmFtZQAAABA=\",\"AAAAAQAAAAAAAAAAAAAABkNoYW5nZQAAAAAABAAAAAAAAAAFYWZ0ZXIAAAAAAAAQAAAAAAAAAAZiZWZvcmUAAAAAABAAAAAAAAAABGNlbGwAAAAQAAAAAAAAAAVzaGVldAAAAAAAABA=\",\"AAAAAQAAAAAAAAAAAAAABlJldmlldwAAAAAABwAAAAAAAAAMY2hhbmdlX2NvdW50AAAABAAAADNUaGUgZmlyc3QgMjAgY2hhbmdlZCBjZWxscywgYW5kIGhvdyBtYW55IHRoZXJlIGFyZS4AAAAAB2NoYW5nZXMAAAAD6gAAB9AAAAAGQ2hhbmdlAAAAAAAAAAAACWZpbGVfaGFzaAAAAAAAA+4AAAAgAAAAAAAAAApmaWxlX3BhcnRzAAAAAAPqAAAD7gAAACAAAAAAAAAACWZpbGVfc2l6ZQAAAAAAAAQAAABRSG93IG1hbnkgZm9ybXVsYXMgd2VyZSBjb21wdXRlZCBhZ2FpbiBhbmQgZm91bmQgZXF1YWwgdG8gdGhlIHJlc3VsdHMgaW4gdGhlIGZpbGUuAAAAAAAACGZvcm11bGFzAAAABAAAADxUaGUgcGVvcGxlIHdob3NlIGNhbGN1bGF0aW9uIGNoYW5nZXMsIGFwcGVhcnMgb3IgZGlzYXBwZWFycy4AAAAJbXVzdF9zaWduAAAAAAAD6gAAABM=\",\"AAAAAQAAAAAAAAAAAAAABlN0YXR1cwAAAAAACwAAAEhQcmVzZW50LCBoZWxkIGZvciBub2JvZHkgYW5kIG5vdCB5ZXQgZGlzdHJpYnV0ZWQgb3Igbm90IGdpdmVuIHRvIGFueW9uZS4AAAAJYXZhaWxhYmxlAAAAAAAACwAAAAAAAAAEaGVsZAAAAAsAAAAAAAAABW93bmVyAAAAAAAAEwAAAAAAAAAEcGFpZAAAAAsAAAAAAAAABnBheWVlcwAAAAAD6gAAB9AAAAAFUGF5ZWUAAAAAAACfV2hhdCBpcyB3cm9uZyB3aXRoIHRoZSBhY3RpdmUgdmVyc2lvbiBmb3IgdGhlIG1vbmV5IHJlY2VpdmVkLCBpZiBhbnl0aGluZzogdGhlIG51bWJlcgpvZiBhbiBbYEVycm9yYF0uIFRoZSBsaW5lIGNvbmNlcm5lZCBtYXkgZ2V0IG5vdGhpbmcuIFRoZSBvdGhlcnMgYXJlIHBhaWQuAAAAAAdwcm9ibGVtAAAAA+gAAAAEAAAAAAAAAAhyZWNlaXZlZAAAAAsAAAAAAAAABXRpdGxlAAAAAAAAEAAAAAAAAAAFdG9rZW4AAAAAAAATAAAAAAAAAAd2ZXJzaW9uAAAAAAQAAAAAAAAAB3dhaXRpbmcAAAAD6gAAA+4AAAAg\",\"AAAABQAAAAAAAAAAAAAABlNpZ25lZAAAAAAAAQAAAAZzaWduZWQAAAAAAAIAAAAAAAAAAmJ5AAAAAAATAAAAAQAAAAAAAAAJZmlsZV9oYXNoAAAAAAAD7gAAACAAAAAAAAAAAg==\",\"AAAAAQAAAAAAAAAAAAAAB1BheW1lbnQAAAAAAwAAAAAAAAAHYWRkcmVzcwAAAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAA0YGZhbHNlYDogdGhlIHRyYW5zZmVyIGZhaWxlZCBhbmQgdGhlIGFtb3VudCBpcyBoZWxkLgAAAAlkZWxpdmVyZWQAAAAAAAAB\",\"AAAAAQAAAAAAAAAAAAAAB1JlZnVzYWwAAAAABQAAAAAAAAAEY2VsbAAAABAAAAAAAAAACGV4cGVjdGVkAAAAEAAAAAAAAAAFZm91bmQAAAAAAAAQAAAAPVN1Y2ggYXMgYHZhbHVlX2ZvcmdlZGAuIFRoZSBmdWxsIGxpc3QgaXMgaW4gZG9jcy9SRUZVU0FMUy5tZC4AAAAAAAAGcmVhc29uAAAAAAARAAAAAAAAAAVzaGVldAAAAAAAABA=\",\"AAAAAgAAAAAAAAAAAAAAB1ZlcmRpY3QAAAAAAwAAAAEAAAAAAAAAB1JlZnVzZWQAAAAAAQAAB9AAAAAHUmVmdXNhbAAAAAABAAAAAAAAAAdXYWl0aW5nAAAAAAEAAAfQAAAACFByb3Bvc2FsAAAAAQAAAAAAAAAGQWN0aXZlAAAAAAABAAAABA==\",\"AAAAAQAAAAAAAAAAAAAAB1ZlcnNpb24AAAAABAAAAAAAAAAMYWN0aXZlX3NpbmNlAAAABgAAAAAAAAAIcHJvcG9zZXIAAAATAAAAAAAAAAZyZXZpZXcAAAAAB9AAAAAGUmV2aWV3AAAAAAAAAAAABnNpZ25lZAAAAAAD6gAAABM=\",\"AAAABQAAAAAAAAAAAAAAB0NsYWltZWQAAAAAAQAAAAdjbGFpbWVkAAAAAAIAAAAAAAAAAnRvAAAAAAATAAAAAQAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAI=\",\"AAAABQAAAAAAAAAAAAAAB1JlZnVzZWQAAAAAAQAAAAdyZWZ1c2VkAAAAAAMAAAAAAAAAAmJ5AAAAAAATAAAAAQAAAAAAAAAJZmlsZV9oYXNoAAAAAAAD7gAAACAAAAAAAAAAAAAAAAdyZWZ1c2FsAAAAB9AAAAAHUmVmdXNhbAAAAAAAAAAAAg==\",\"AAAAAQAAAAAAAAAAAAAACFByb3Bvc2FsAAAABQAAAAAAAAAKZXhwaXJlc19hdAAAAAAABgAAAAAAAAAIcHJvcG9zZXIAAAATAAAAAAAAAAhyZXBsYWNlcwAAAAQAAAAAAAAABnJldmlldwAAAAAH0AAAAAZSZXZpZXcAAAAAAAAAAAAGc2lnbmVkAAAAAAPqAAAAEw==\",\"AAAABQAAAAAAAAAAAAAACFByb3Bvc2VkAAAAAQAAAAhwcm9wb3NlZAAAAAQAAAAAAAAAAmJ5AAAAAAATAAAAAQAAAAAAAAAJZmlsZV9oYXNoAAAAAAAD7gAAACAAAAAAAAAAAAAAAAxjaGFuZ2VfY291bnQAAAAEAAAAAAAAAAAAAAAJbXVzdF9zaWduAAAAAAAD6gAAABMAAAAAAAAAAg==\",\"AAAABQAAAAAAAAAAAAAACUFjdGl2YXRlZAAAAAAAAAEAAAAJYWN0aXZhdGVkAAAAAAAAAgAAAAAAAAAHdmVyc2lvbgAAAAAEAAAAAQAAAAAAAAAJZmlsZV9oYXNoAAAAAAAD7gAAACAAAAAAAAAAAg==\",\"AAAABQAAAAAAAAAAAAAACUNhbmNlbGxlZAAAAAAAAAEAAAAJY2FuY2VsbGVkAAAAAAAAAgAAAAAAAAACYnkAAAAAABMAAAABAAAAAAAAAAlmaWxlX2hhc2gAAAAAAAPuAAAAIAAAAAAAAAAC\"]"));
/** Above, a file travels in several transactions. */
var DIRECT_BYTES = 5e4;
var PART_BYTES = 6e4;
var mistake = (code) => spec.errorCases().find((one) => one.value === code);
/** The name of an error in contracts/schedule/src/types.rs. */
var errorName = (code) => `${mistake(code)?.name ?? `Error ${code}`}`;
/** What the contract says when it is called the wrong way, in plain words. */
function explainCode(code) {
	const words = errorName(code).replace(/\B[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`);
	return `${mistake(code)?.doc ?? ""}`.replace(/\s+/g, " ").trim() || words;
}
function toVerdict(raw) {
	const [value] = raw.values;
	if (raw.tag === "Refused") return {
		kind: "refused",
		refusal: value
	};
	if (raw.tag === "Waiting") return {
		kind: "waiting",
		proposal: value
	};
	return {
		kind: "active",
		version: value
	};
}
var Schedule = class Schedule {
	network;
	address;
	constructor(network, 
	/** The address of the contract, where the money arrives. */
	address) {
		this.network = network;
		this.address = address;
	}
	/** Creates a contract. Its code is on the network already: only its address is new. */
	static async deploy(network, by, options) {
		const { owner, token, title } = options;
		const call = Operation.createCustomContract({
			address: Address.fromString(by.address),
			wasmHash: options.codeHash,
			constructorArgs: spec.funcArgsToScVals("__constructor", {
				owner,
				token,
				title
			}),
			salt: crypto.getRandomValues(/* @__PURE__ */ new Uint8Array(32))
		});
		const { hash, value } = await network.invoke(call, by);
		return {
			hash,
			value: new Schedule(network, Address.fromScVal(value).toString())
		};
	}
	status() {
		return this.read("status", {});
	}
	/** The verdict on a file, without keeping anything. */
	async check(file) {
		return toVerdict(await this.read("check", { file }));
	}
	/** What a waiting version, or the active one, gives to each person for some total. */
	preview(fileHash, total) {
		return this.read("preview", {
			file_hash: fileHash ?? void 0,
			total
		});
	}
	proposal(fileHash) {
		return this.read("proposal", { file_hash: fileHash });
	}
	version(number) {
		return this.read("version", { number });
	}
	/** The exact signed file, put together from the contract and checked against its hash. */
	async file(review) {
		const file = join(await Promise.all(review.file_parts.map((hash) => this.read("part", { hash }))));
		if (toHex(await sha256(file)) !== toHex(review.file_hash)) throw new Rejected("The file received is not the one that was signed.");
		return file;
	}
	/** Proposes a file as the next version. A file that breaks a rule gets a named refusal. */
	async propose(from, file, progress) {
		if (file.length <= DIRECT_BYTES) {
			const written = await this.write("propose", {
				from: from.address,
				file
			}, from);
			return {
				...written,
				value: toVerdict(written.value)
			};
		}
		const parts = [];
		for (let at = 0; at < file.length; at += PART_BYTES) {
			const part = file.slice(at, at + PART_BYTES);
			parts.push((await this.write("put_part", { part }, from)).value);
			progress?.(Math.min(1, (at + PART_BYTES) / file.length));
		}
		const call = {
			from: from.address,
			file_hash: await sha256(file),
			parts
		};
		const written = await this.write("propose_parts", call, from);
		return {
			...written,
			value: toVerdict(written.value)
		};
	}
	/** Signs a waiting version for one or several people, in one transaction. */
	async sign(people, fileHash, payer = people[0]) {
		const call = {
			people: people.map((person) => person.address),
			file_hash: fileHash
		};
		const written = await this.write("sign", call, payer, people);
		return {
			...written,
			value: toVerdict(written.value)
		};
	}
	cancel(from, fileHash) {
		return this.write("cancel", {
			from: from.address,
			file_hash: fileHash
		}, from);
	}
	/** Pays everyone. Anybody can ask for it. */
	distribute(by) {
		return this.write("distribute", {}, by);
	}
	/** Collects held money. Opens the account of the person to this currency if needed. */
	claim(person) {
		return this.write("claim", { person: person.address }, person);
	}
	extend(by) {
		return this.write("extend", {}, by);
	}
	call(method, values) {
		const args = spec.funcArgsToScVals(method, values);
		return Operation.invokeContractFunction({
			contract: this.address,
			function: method,
			args
		});
	}
	async read(method, values) {
		return unwrap(method, await this.network.read(this.call(method, values)));
	}
	async write(method, values, by, others = []) {
		const receipt = await this.network.invoke(this.call(method, values), by, others);
		return {
			hash: receipt.hash,
			value: unwrap(method, receipt.value)
		};
	}
};
/** The answer of a function that can fail is wrapped once more by the library. */
function unwrap(method, value) {
	const native = spec.funcResToNative(method, value);
	return native instanceof Ok ? native.unwrap() : native;
}
// web/src/lib/wasm.ts
var Wasm = class {
	exports;
	constructor(exports) {
		this.exports = exports;
	}
	static async open(wasm) {
		const { instance } = await WebAssembly.instantiate(wasm, {});
		return instance.exports;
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
// web/src/lib/engine.ts
var Engine = class Engine extends Wasm {
	static async load(wasm) {
		return new Engine(await Wasm.open(wasm));
	}
	/**
	* What the contract would read in a file, for the money it has received. If only this amount
	* is a problem, the schedule is there too.
	*/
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
};
// scripts/terminal.ts
var terminal_exports = /* @__PURE__ */ __exportAll({
	bold: () => bold,
	dim: () => dim,
	dollars: () => dollars,
	expect: () => expect,
	green: () => green,
	link: () => link,
	loadDeployment: () => loadDeployment,
	loadEngine: () => loadEngine,
	read: () => read,
	red: () => red,
	root: () => root,
	say: () => say,
	title: () => title,
	yellow: () => yellow
});
/** The scripts run from prebuilt/cli. */
var root = new URL("../../", import.meta.url);
var read = async (path) => new Uint8Array(await readFile(new URL(path, root)));
var loadEngine = async () => Engine.load(await read("prebuilt/engine.wasm"));
var loadDeployment = async () => JSON.parse(new TextDecoder().decode(await read("prebuilt/deployment.json")));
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
/** Stops everything if something is not as told. */
function expect(what, found, wanted) {
	if (`${found}` === `${wanted}`) return;
	console.error(red(`\n   Not as told. ${what}: ${found} instead of ${wanted}`));
	process.exit(1);
}
var dollars = (units) => Number(units) / Number(ONE);
export { fromHex as C, ONE as D, toHex as E, formatAmount as O, fromBase64 as S, toBase64 as T, Network as _, link as a, Rejected as b, read as c, terminal_exports as d, title as f, EXPLORER as g, explainCode as h, green as i, formatChange as k, root as l, errorName as m, dollars as n, loadDeployment as o, Schedule as p, expect as r, loadEngine as s, bold as t, say as u, PASSPHRASE as v, sha256 as w, newSigner as x, RPC as y };
