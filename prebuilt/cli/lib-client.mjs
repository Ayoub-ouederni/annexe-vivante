import { A as SorobanTransactionData, B as hexToUint8Array, C as Contract, D as Address, E as Operation, L as ScVal, M as SorobanCredentials, R as ContractExecutableExternalRef, _ as clientMethodNames, a as pendingSigners, b as TransactionBuilder, d as toSignAuthEntry, f as toSignTransaction, g as RpcServer, h as getAddressCredentials, i as implementsToString, j as SorobanAuthorizationEntry, m as authorizeEntry, n as contractErrorPattern, o as withExponentialBackoff, p as walletSigningKey, r as getAccount, s as Err, t as Spec, u as signerAddress, v as assembleTransaction, w as SorobanDataBuilder, y as Api, z as base64ToUint8Array } from "./lib-spec.mjs";
// node_modules/@stellar/stellar-sdk/lib/esm/contract/errors.js
var ExpiredStateError = class extends Error {};
var RestoreFailureError = class extends Error {};
var NeedsMoreSignaturesError = class extends Error {};
var NoSignatureNeededError = class extends Error {};
var NoUnsignedNonInvokerAuthEntriesError = class extends Error {};
var NoSignerError = class extends Error {};
var NotYetSimulatedError = class extends Error {};
var FakeAccountError = class extends Error {};
var SimulationFailedError = class extends Error {};
var InternalWalletError = class extends Error {};
var ExternalServiceError = class extends Error {};
var InvalidClientRequestError = class extends Error {};
var UserRejectedError = class extends Error {};
var SendFailedError = class extends Error {};
var SendResultOnlyError = class extends Error {};
var TransactionStillPendingError = class extends Error {};
// node_modules/@stellar/stellar-sdk/lib/esm/contract/sent_transaction.js
var SentTransaction = class SentTransaction {
	constructor(assembled) {
		this.assembled = assembled;
		const { server, allowHttp, headers, rpcUrl } = this.assembled.options;
		this.server = server ?? new RpcServer(rpcUrl, {
			allowHttp,
			headers
		});
	}
	assembled;
	server;
	/**
	* The result of calling `sendTransaction` to broadcast the transaction to the
	* network.
	*/
	sendTransactionResponse;
	/**
	* If `sendTransaction` completes successfully (which means it has `status: 'PENDING'`),
	* then `getTransaction` will be called in a loop for
	* {@link MethodOptions.timeoutInSeconds} seconds. This array contains all
	* the results of those calls.
	*/
	getTransactionResponseAll;
	/**
	* The most recent result of calling `getTransaction`, from the
	* `getTransactionResponseAll` array.
	*/
	getTransactionResponse;
	static Errors = {
		SendFailed: SendFailedError,
		SendResultOnly: SendResultOnlyError,
		TransactionStillPending: TransactionStillPendingError
	};
	/**
	* Initialize a `SentTransaction` from {@link AssembledTransaction}
	* `assembled`, passing an optional {@link Watcher} `watcher`. This will also
	* send the transaction to the network.
	*/
	static init = async (assembled, watcher) => {
		return await new SentTransaction(assembled).send(watcher);
	};
	send = async (watcher) => {
		this.sendTransactionResponse = await this.server.sendTransaction(this.assembled.signed);
		if (this.sendTransactionResponse.status !== "PENDING") throw new SentTransaction.Errors.SendFailed(`Sending the transaction to the network failed!
${JSON.stringify(this.sendTransactionResponse, null, 2)}`);
		if (watcher?.onSubmitted) watcher.onSubmitted(this.sendTransactionResponse);
		const { hash } = this.sendTransactionResponse;
		const timeoutInSeconds = this.assembled.options.timeoutInSeconds ?? 300;
		this.getTransactionResponseAll = await withExponentialBackoff(async () => {
			const tx = await this.server.getTransaction(hash);
			if (watcher?.onProgress) watcher.onProgress(tx);
			return tx;
		}, (resp) => resp.status === Api.GetTransactionStatus.NOT_FOUND, timeoutInSeconds);
		this.getTransactionResponse = this.getTransactionResponseAll[this.getTransactionResponseAll.length - 1];
		if (this.getTransactionResponse.status === Api.GetTransactionStatus.NOT_FOUND) throw new SentTransaction.Errors.TransactionStillPending(`Waited ${timeoutInSeconds} seconds for transaction to complete, but it did not. Returning anyway. Check the transaction status manually. Sent transaction: ${JSON.stringify(this.sendTransactionResponse, null, 2)}
All attempts to get the result: ${JSON.stringify(this.getTransactionResponseAll, null, 2)}`);
		return this;
	};
	get result() {
		if ("getTransactionResponse" in this && this.getTransactionResponse) {
			if ("returnValue" in this.getTransactionResponse) return this.assembled.options.parseResultXdr(this.getTransactionResponse.returnValue);
			throw new Error("Transaction failed! Cannot parse result.");
		}
		if (this.sendTransactionResponse) {
			const errorResult = this.sendTransactionResponse.errorResult?.result;
			if (errorResult) throw new SentTransaction.Errors.SendFailed(`Transaction simulation looked correct, but attempting to send the transaction failed. Check \`simulation\` and \`sendTransactionResponseAll\` to troubleshoot. Decoded \`sendTransactionResponse.errorResultXdr\`: ${errorResult}`);
			throw new SentTransaction.Errors.SendResultOnly(`Transaction was sent to the network, but not yet awaited. No result to show. Await transaction completion with \`getTransaction(sendTransactionResponse.hash)\``);
		}
		throw new Error(`Sending transaction failed: ${JSON.stringify(this.assembled.signed)}`);
	}
};
// node_modules/@stellar/stellar-sdk/lib/esm/contract/assembled_transaction.js
var AssembledTransaction = class AssembledTransaction {
	constructor(options) {
		this.options = options;
		this.options.simulate = this.options.simulate ?? true;
		const { server, allowHttp, headers, rpcUrl } = this.options;
		this.server = server ?? new RpcServer(rpcUrl, {
			allowHttp,
			headers
		});
	}
	options;
	/**
	* The TransactionBuilder as constructed in
	* {@link AssembledTransaction}.build. Feel free set `simulate: false` to modify
	* this object before calling `tx.simulate()` manually. Example:
	*
	* ```ts
	* const tx = await myContract.myMethod(
	*   { args: 'for', my: 'method', ... },
	*   { simulate: false }
	* );
	* tx.raw.setLedgerbounds(0, latestLedger + 100)
	* await tx.simulate();
	* ```
	*/
	raw;
	/**
	* Stores the original operation from `buildWithOp` for reuse during
	* automatic state restoration rebuilds.
	*/
	originalOp;
	/**
	* The Transaction as it was built with `raw.build()` right before
	* simulation. Once this is set, modifying `raw` will have no effect unless
	* you call `tx.simulate()` again.
	*/
	built;
	/**
	* The result of the transaction simulation. This is set after the first call
	* to `simulate`. It is difficult to serialize and deserialize, so it is not
	* included in the `toJson` and `fromJson` methods. See `simulationData`
	* cached, serializable access to the data needed by AssembledTransaction
	* logic.
	*/
	simulation;
	/**
	* Cached simulation result. This is set after the first call to
	* {@link AssembledTransaction.simulationData}, and is used to facilitate
	* serialization and deserialization of the AssembledTransaction.
	*
	* Most of the time, if you need this data, you can call
	* `tx.simulation.result`.
	*
	* If you need access to this data after a transaction has been serialized
	* and then deserialized, you can call `simulationData.result`.
	*/
	simulationResult;
	/**
	* Cached simulation transaction data. This is set after the first call to
	* {@link AssembledTransaction.simulationData}, and is used to facilitate
	* serialization and deserialization of the AssembledTransaction.
	*
	* Most of the time, if you need this data, you can call
	* `simulation.transactionData`.
	*
	* If you need access to this data after a transaction has been serialized
	* and then deserialized, you can call `simulationData.transactionData`.
	*/
	simulationTransactionData;
	/**
	* The Soroban server to use for all RPC calls. This is constructed from the
	* `rpcUrl` in the options.
	*/
	server;
	/**
	* The signed transaction.
	*/
	signed;
	/**
	* A list of the most important errors that various AssembledTransaction
	* methods can throw. Feel free to catch specific errors in your application
	* logic.
	*/
	static Errors = {
		ExpiredState: ExpiredStateError,
		RestorationFailure: RestoreFailureError,
		NeedsMoreSignatures: NeedsMoreSignaturesError,
		NoSignatureNeeded: NoSignatureNeededError,
		NoUnsignedNonInvokerAuthEntries: NoUnsignedNonInvokerAuthEntriesError,
		NoSigner: NoSignerError,
		NotYetSimulated: NotYetSimulatedError,
		FakeAccount: FakeAccountError,
		SimulationFailed: SimulationFailedError,
		InternalWalletError,
		ExternalServiceError,
		InvalidClientRequest: InvalidClientRequestError,
		UserRejected: UserRejectedError
	};
	/**
	* Serialize the AssembledTransaction to a JSON string. This is useful for
	* saving the transaction to a database or sending it over the wire for
	* multi-auth workflows. `fromJson` can be used to deserialize the
	* transaction. This only works with transactions that have been simulated.
	*/
	toJson() {
		return JSON.stringify({
			method: this.options.method,
			tx: this.built?.toXdr(),
			simulationResult: {
				auth: this.simulationData.result.auth.map((a) => a.toXdr("base64")),
				retval: this.simulationData.result.retval.toXdr("base64")
			},
			simulationTransactionData: this.simulationData.transactionData.toXdr("base64")
		});
	}
	/**
	* @deprecated Use {@link toJson} instead. Kept so existing callers and the
	* `JSON.stringify` protocol hook keep working.
	*/
	toJSON() {
		return this.toJson();
	}
	/**
	* Validate that a built transaction is a single invokeContract operation
	* targeting the expected contract, and return the parsed InvokeContractArgs.
	*/
	static validateInvokeContractOp(built, expectedContractId) {
		if (built.operations.length !== 1) throw new Error("Transaction envelope must contain exactly one operation.");
		const operation = built.operations[0];
		if (operation.type !== "invokeHostFunction") throw new Error("Transaction envelope does not contain an invokeHostFunction operation.");
		const invokeOp = operation;
		if (invokeOp.func.type !== "hostFunctionTypeInvokeContract") throw new Error("Transaction envelope does not contain an invokeContract host function.");
		const invokeContractArgs = invokeOp.func.value;
		let contractAddress;
		let functionName;
		try {
			contractAddress = invokeContractArgs.contractAddress;
			functionName = invokeContractArgs.functionName.toString();
		} catch {
			throw new Error("Could not extract contract address or method name from the transaction envelope.");
		}
		if (!contractAddress || !functionName) throw new Error("Could not extract contract address or method name from the transaction envelope.");
		const xdrContractId = Address.fromScAddress(contractAddress).toString();
		if (xdrContractId !== expectedContractId) throw new Error(`Transaction envelope targets contract ${xdrContractId}, but this Client is configured for ${expectedContractId}.`);
		return invokeContractArgs;
	}
	static fromJson(options, { tx, simulationResult, simulationTransactionData }) {
		const txn = new AssembledTransaction(options);
		txn.built = TransactionBuilder.fromXdr(tx, options.networkPassphrase);
		const xdrMethod = AssembledTransaction.validateInvokeContractOp(txn.built, options.contractId).functionName.toString();
		if (xdrMethod !== options.method) throw new Error(`Transaction envelope calls method '${xdrMethod}', but the provided method is '${options.method}'.`);
		txn.simulationResult = {
			auth: simulationResult.auth.map((a) => SorobanAuthorizationEntry.fromXdr(a, "base64")),
			retval: ScVal.fromXdr(simulationResult.retval, "base64")
		};
		txn.simulationTransactionData = SorobanTransactionData.fromXdr(simulationTransactionData, "base64");
		return txn;
	}
	/**
	* @deprecated Use {@link fromJson} instead.
	*/
	static fromJSON(...args) {
		return AssembledTransaction.fromJson(...args);
	}
	/**
	* Serialize the AssembledTransaction to a base64-encoded XDR string.
	*/
	toXdr() {
		if (!this.built) throw new Error("Transaction has not yet been simulated; call `AssembledTransaction.simulate` first.");
		return this.built?.toEnvelope().toXdr("base64");
	}
	/**
	* Deserialize the AssembledTransaction from a base64-encoded XDR string.
	*/
	static fromXdr(options, encodedXDR, spec) {
		const built = TransactionBuilder.fromXdr(encodedXDR, options.networkPassphrase);
		const method = AssembledTransaction.validateInvokeContractOp(built, options.contractId).functionName.toString();
		const txn = new AssembledTransaction({
			...options,
			method,
			parseResultXdr: (result) => spec.funcResToNative(method, result)
		});
		txn.built = built;
		return txn;
	}
	/**
	* @deprecated Use {@link toXdr} instead.
	* Deprecated in version v17.0.0
	*/
	toXDR() {
		return this.toXdr();
	}
	/**
	* @deprecated Use {@link AssembledTransaction.fromXdr} instead.
	* Deprecated in version v17.0.0
	*/
	static fromXDR(...args) {
		return AssembledTransaction.fromXdr(...args);
	}
	handleWalletError(error) {
		if (!error) return;
		const { message, code } = error;
		const fullMessage = `${message}${error.ext ? ` (${error.ext.join(", ")})` : ""}`;
		switch (code) {
			case -1: throw new AssembledTransaction.Errors.InternalWalletError(fullMessage);
			case -2: throw new AssembledTransaction.Errors.ExternalServiceError(fullMessage);
			case -3: throw new AssembledTransaction.Errors.InvalidClientRequest(fullMessage);
			case -4: throw new AssembledTransaction.Errors.UserRejected(fullMessage);
			default: throw new Error(`Unhandled error: ${fullMessage}`);
		}
	}
	/**
	* Construct a new AssembledTransaction. This is the main way to create a new
	* AssembledTransaction; the constructor is private.
	*
	* This is an asynchronous constructor for two reasons:
	*
	* 1. It needs to fetch the account from the network to get the current
	*   sequence number.
	* 2. It needs to simulate the transaction to get the expected fee.
	*
	* If you don't want to simulate the transaction, you can set `simulate` to
	* `false` in the options.
	*
	* If you need to create an operation other than `invokeHostFunction`, you
	* can use {@link AssembledTransaction.buildWithOp} instead.
	*
	* @example
	* ```ts
	* const tx = await AssembledTransaction.build({
	*   ...,
	*   simulate: false,
	* })
	* ```
	*/
	static build(options) {
		const contract = new Contract(options.contractId);
		return AssembledTransaction.buildWithOp(contract.call(options.method, ...options.args ?? []), options);
	}
	/**
	* Construct a new AssembledTransaction, specifying an Operation other than
	* `invokeHostFunction` (the default used by {@link AssembledTransaction.build}).
	*
	* Note: `AssembledTransaction` currently assumes these operations can be
	* simulated. This is not true for classic operations; only for those used by
	* Soroban Smart Contracts like `invokeHostFunction` and `createCustomContract`.
	*
	* @example
	* ```ts
	* const tx = await AssembledTransaction.buildWithOp(
	*   Operation.createCustomContract({ ... });
	*   {
	*     ...,
	*     simulate: false,
	*   }
	* )
	* ```
	*/
	static async buildWithOp(operation, options) {
		const tx = new AssembledTransaction(options);
		tx.originalOp = operation;
		const account = await getAccount(options, tx.server);
		tx.raw = new TransactionBuilder(account, {
			fee: options.fee ?? "100",
			networkPassphrase: options.networkPassphrase
		}).setTimeout(options.timeoutInSeconds ?? 300).addOperation(operation);
		if (options.simulate) await tx.simulate();
		return tx;
	}
	static async buildFootprintRestoreTransaction(options, sorobanData, account) {
		const tx = new AssembledTransaction(options);
		tx.raw = new TransactionBuilder(account, {
			fee: options.fee ?? "100",
			networkPassphrase: options.networkPassphrase
		}).setSorobanData(sorobanData instanceof SorobanDataBuilder ? sorobanData.build() : sorobanData).addOperation(Operation.restoreFootprint({})).setTimeout(options.timeoutInSeconds ?? 300);
		await tx.simulate({ restore: false });
		return tx;
	}
	simulate = async ({ restore, useUpgradedAuth } = {}) => {
		if (!this.built) {
			if (!this.raw) throw new Error("Transaction has not yet been assembled; call `AssembledTransaction.build` first.");
			this.built = this.raw.build();
		}
		restore = restore ?? this.options.restore;
		useUpgradedAuth = useUpgradedAuth ?? this.options.useUpgradedAuth;
		delete this.simulationResult;
		delete this.simulationTransactionData;
		this.simulation = await this.server.simulateTransaction(this.built, void 0, void 0, useUpgradedAuth);
		if (restore && Api.isSimulationRestore(this.simulation)) {
			const account = await getAccount(this.options, this.server);
			const result = await this.restoreFootprint(this.simulation.restorePreamble, account);
			if (result.status === Api.GetTransactionStatus.SUCCESS) {
				const op = this.originalOp ? this.originalOp : new Contract(this.options.contractId).call(this.options.method, ...this.options.args ?? []);
				this.raw = new TransactionBuilder(account, {
					fee: this.options.fee ?? "100",
					networkPassphrase: this.options.networkPassphrase
				}).addOperation(op).setTimeout(this.options.timeoutInSeconds ?? 300);
				delete this.built;
				await this.simulate({ useUpgradedAuth });
				return this;
			}
			throw new AssembledTransaction.Errors.RestorationFailure(`Automatic restore failed! You set 'restore: true' but the attempted restore did not work. Result:
${JSON.stringify(result)}`);
		}
		if (Api.isSimulationSuccess(this.simulation)) this.built = assembleTransaction(this.built, this.simulation).build();
		return this;
	};
	get simulationData() {
		if (this.simulationResult && this.simulationTransactionData) return {
			result: this.simulationResult,
			transactionData: this.simulationTransactionData
		};
		const simulation = this.simulation;
		if (!simulation) throw new AssembledTransaction.Errors.NotYetSimulated("Transaction has not yet been simulated");
		if (Api.isSimulationError(simulation)) throw new AssembledTransaction.Errors.SimulationFailed(`Transaction simulation failed: "${simulation.error}"`);
		if (Api.isSimulationRestore(simulation)) throw new AssembledTransaction.Errors.ExpiredState(`You need to restore some contract state before you can invoke this method.
You can set \`restore\` to true in the method options in order to automatically restore the contract state when needed.`);
		this.simulationResult = simulation.result ?? {
			auth: [],
			retval: ScVal.scvVoid()
		};
		this.simulationTransactionData = simulation.transactionData.build();
		return {
			result: this.simulationResult,
			transactionData: this.simulationTransactionData
		};
	}
	get result() {
		try {
			if (!this.simulationData.result) throw new Error("No simulation result!");
			return this.options.parseResultXdr(this.simulationData.result.retval);
		} catch (e) {
			if (!implementsToString(e)) throw e;
			const err = this.parseError(e.toString());
			if (err) return err;
			throw e;
		}
	}
	parseError(errorMessage) {
		if (!this.options.errorTypes) return void 0;
		const match = errorMessage.match(contractErrorPattern);
		if (!match) return void 0;
		const i = parseInt(match[1], 10);
		const err = this.options.errorTypes[i];
		if (!err) return void 0;
		return new Err(err);
	}
	/**
	* Sign the transaction with the signTransaction function included previously.
	* If you did not previously include one, you need to include one now.
	*/
	sign = async ({ force = false, signTransaction = this.options.signTransaction, ignoreContractDelegates = false } = {}) => {
		if (!this.built) throw new Error("Transaction has not yet been simulated");
		if (!force && this.isReadCall) throw new AssembledTransaction.Errors.NoSignatureNeeded("This is a read call. It requires no signature or sending. Use `force: true` to sign and send anyway.");
		const signTx = toSignTransaction(signTransaction, this.options.networkPassphrase);
		if (!signTx) throw new AssembledTransaction.Errors.NoSigner("You must provide a signTransaction function, either when calling `signAndSend` or when initializing your Client");
		if (!this.options.publicKey) throw new AssembledTransaction.Errors.FakeAccount("This transaction was constructed using a default account. Provide a valid publicKey in the AssembledTransactionOptions.");
		const sigsNeeded = this.unsignedAddresses({ includeDelegates: !ignoreContractDelegates }).filter((id) => !id.startsWith("C"));
		if (sigsNeeded.length) throw new AssembledTransaction.Errors.NeedsMoreSignatures(`Transaction requires signatures from ${sigsNeeded}. See \`needsNonInvokerSigningBy\` for details.`);
		const timeoutInSeconds = this.options.timeoutInSeconds ?? 300;
		this.built = TransactionBuilder.cloneFrom(this.built, {
			timebounds: void 0,
			sorobanData: this.simulationData.transactionData
		}).setTimeout(timeoutInSeconds).build();
		const signOpts = { networkPassphrase: this.options.networkPassphrase };
		if (this.options.address) signOpts.address = this.options.address;
		if (this.options.submit !== void 0) signOpts.submit = this.options.submit;
		if (this.options.submitUrl) signOpts.submitUrl = this.options.submitUrl;
		const { signedTxXdr: signature, error } = await signTx(this.built.toXdr(), signOpts);
		this.handleWalletError(error);
		this.signed = TransactionBuilder.fromXdr(signature, this.options.networkPassphrase);
	};
	/**
	* Sends the transaction to the network to return a `SentTransaction` that
	* keeps track of all the attempts to fetch the transaction. Optionally pass
	* a {@link Watcher} that allows you to keep track of the progress as the
	* transaction is sent and processed.
	*/
	async send(watcher) {
		if (!this.signed) throw new Error("The transaction has not yet been signed. Run `sign` first, or use `signAndSend` instead.");
		return await SentTransaction.init(this, watcher);
	}
	/**
	* Sign the transaction with the `signTransaction` function included previously.
	* If you did not previously include one, you need to include one now.
	* After signing, this method will send the transaction to the network and
	* return a `SentTransaction` that keeps track of all the attempts to fetch
	* the transaction. You may pass a {@link Watcher} to keep
	* track of this progress.
	*/
	signAndSend = async ({ force = false, signTransaction = this.options.signTransaction, ignoreContractDelegates = false, watcher } = {}) => {
		if (!this.signed) {
			const signer = toSignTransaction(signTransaction || this.options.signTransaction, this.options.networkPassphrase);
			const wrappedSignTransaction = this.options.submit && signer ? (tx, opts) => signer(tx, {
				...opts,
				submit: false
			}) : signTransaction;
			await this.sign({
				force,
				signTransaction: wrappedSignTransaction,
				ignoreContractDelegates
			});
		}
		return this.send(watcher);
	};
	/**
	* Lists each address in the address-credential auth entries that still
	* lacks a signature (or every such address, with `includeAlreadySigned`):
	* the top-level address, plus the CAP-71 delegates under a `C…` account,
	* signed or not. On p27 a `G…` account's delegates are never listed. Source
	* account credentials are skipped, since the envelope signature covers them;
	* address credentials are listed even when their address is the transaction
	* source.
	*
	* An unsigned `C…` account stays listed even once its delegates have signed;
	* filter it out if it authorizes only through delegates. `signAuthEntries`
	* signs top-level addresses only; sign delegates with `authorizeEntry` and
	* `forAddress`.
	* This is a signature-presence heuristic, not an authorization check: it
	* does not see custom account policy or requirements raised inside
	* `__check_auth`. The contract auth guide covers the caveats.
	*/
	needsNonInvokerSigningBy = ({ includeAlreadySigned = false } = {}) => this.unsignedAddresses({
		includeAlreadySigned,
		includeDelegates: true
	});
	unsignedAddresses({ includeAlreadySigned = false, includeDelegates }) {
		if (!this.built) throw new Error("Transaction has not yet been simulated");
		if (!("operations" in this.built)) throw new Error(`Unexpected Transaction type; no operations: ${JSON.stringify(this.built)}`);
		const rawInvokeHostFunctionOp = this.built.operations[0];
		return [...new Set((rawInvokeHostFunctionOp.auth ?? []).flatMap((entry) => pendingSigners(entry.credentials, {
			includeSigned: includeAlreadySigned,
			includeDelegates
		})))];
	}
	/**
	* If {@link AssembledTransaction#needsNonInvokerSigningBy} returns a
	* non-empty list, you can serialize the transaction with `toJson`, send it to
	* the owner of one of the public keys in the map, deserialize with
	* `txFromJson`, and call this method on their machine. Internally, this will
	* use `signAuthEntry` function from connected `wallet` for each.
	*
	* Then, re-serialize the transaction and either send to the next
	* `needsNonInvokerSigningBy` owner, or send it back to the original account
	* who simulated the transaction so they can {@link AssembledTransaction.sign}
	* the transaction envelope and {@link AssembledTransaction.send} it to the
	* network.
	*
	* Sending to all `needsNonInvokerSigningBy` owners in parallel is not
	* currently supported!
	*
	* Only top-level address credentials are selected; delegate nodes and
	* requirements raised inside a custom account's `__check_auth` are not.
	* `needsNonInvokerSigningBy` also lists `C…` delegates, which this method
	* rejects, and keeps a `C…` account listed after its delegates sign, so a
	* loop until that list is empty may never finish. Sign delegates with
	* `authorizeEntry` and `forAddress` instead.
	*
	* With the default authorizer, the wallet's returned `signerAddress` names
	* the key the signature is verified against, which may differ from `address`.
	*/
	signAuthEntries = async ({ expiration, signAuthEntry = this.options.signAuthEntry, address: addressArg, authorizeEntry: authorizeEntry$1 = authorizeEntry } = {}) => {
		if (!this.built) throw new Error("Transaction has not yet been assembled or simulated");
		const derivedAddress = signerAddress(signAuthEntry);
		const address = addressArg ?? derivedAddress ?? this.options.publicKey;
		const noEntriesFor = () => {
			const base = `No auth entries for public key "${address}"`;
			if (addressArg != null || derivedAddress !== void 0) return base;
			const unnamed = "`address` was not given and `signAuthEntry` does not name one";
			const fix = "Pass `address` to say who is signing.";
			return address === void 0 ? `No account to sign for: ${unnamed}. ${fix}` : `${base}; ${unnamed}, so it defaulted to the account that built this transaction. ${fix}`;
		};
		const signAuth = toSignAuthEntry(signAuthEntry, this.options.networkPassphrase);
		if (authorizeEntry$1 === authorizeEntry) {
			const unsigned = this.unsignedAddresses({ includeDelegates: false });
			if (address !== void 0 && !unsigned.includes(address) && this.needsNonInvokerSigningBy().includes(address)) throw new AssembledTransaction.Errors.NoSignatureNeeded(`"${address}" is an unsigned delegate, and \`signAuthEntries\` signs top-level addresses only. Sign it with \`authorizeEntry\` and \`forAddress\`.`);
			if (unsigned.length === 0) throw new AssembledTransaction.Errors.NoUnsignedNonInvokerAuthEntries("No unsigned non-invoker auth entries; maybe you already signed?");
			if (unsigned.indexOf(address ?? "") === -1) throw new AssembledTransaction.Errors.NoSignatureNeeded(noEntriesFor());
			if (!signAuth) throw new AssembledTransaction.Errors.NoSigner("You must provide `signAuthEntry` or a custom `authorizeEntry`");
		}
		const authEntries = this.built.operations[0].auth ?? [];
		let signedAny = false;
		let latestLedger;
		const defaultExpiration = async (credentials, stored) => {
			latestLedger ??= this.server.getLatestLedger().then((ledger) => ledger.sequence);
			const latest = await latestLedger;
			return credentials.type === "sorobanCredentialsAddressWithDelegates" && stored > latest && stored <= latest + 100 ? stored : latest + 100;
		};
		for (const [i, entry] of authEntries.entries()) {
			const credentials = SorobanCredentials.fromXdr(entry.credentials.toXdr());
			const addrAuth = getAddressCredentials(credentials);
			if (addrAuth === null) continue;
			if (Address.fromScAddress(addrAuth.address).toString() !== address) continue;
			const sign = signAuth ?? Promise.resolve;
			authEntries[i] = await authorizeEntry$1(entry, async (preimage) => {
				const { signedAuthEntry, signerAddress: resultAddress, error } = await sign(preimage.toXdr("base64"), { address });
				this.handleWalletError(error);
				const signature = base64ToUint8Array(signedAuthEntry);
				const signingKey = authorizeEntry$1 === authorizeEntry ? walletSigningKey(resultAddress) : void 0;
				return signingKey === void 0 ? signature : {
					signature,
					publicKey: signingKey
				};
			}, await (expiration ?? defaultExpiration(credentials, addrAuth.signatureExpirationLedger)), this.options.networkPassphrase);
			signedAny = true;
		}
		if (!signedAny) throw new AssembledTransaction.Errors.NoSignatureNeeded(noEntriesFor());
	};
	/**
	* Whether this transaction is a read call. This is determined by the
	* simulation result and the transaction data. If the transaction is a read
	* call, it will not need to be signed and sent to the network. If this
	* returns `false`, then you need to call `signAndSend` on this transaction.
	*/
	get isReadCall() {
		const authsCount = this.simulationData.result.auth.length;
		const writeLength = this.simulationData.transactionData.resources.footprint.readWrite.length;
		return authsCount === 0 && writeLength === 0;
	}
	/**
	* Restores the footprint (resource ledger entries that can be read or written)
	* of an expired transaction.
	*
	* The method will:
	* 1. Build a new transaction aimed at restoring the necessary resources.
	* 2. Sign this new transaction if a `signTransaction` handler is provided.
	* 3. Send the signed transaction to the network.
	* 4. Await and return the response from the network.
	*
	* The restore transaction uses the `fee` option (default: {@link BASE_FEE}) as
	* its inclusion fee, and takes its resource fee from its own simulation.
	* `restorePreamble.minResourceFee` is not used.
	*
	* Preconditions:
	* - A `signTransaction` function must be provided during the Client initialization.
	* - The provided `restorePreamble` should include valid transaction data.
	*
	* @throws - Throws an error if no `signTransaction` function is provided during
	* Client initialization.
	* @throws - Throws a custom error if the
	* restore transaction fails, providing the details of the failure.
	*/
	async restoreFootprint(restorePreamble, account) {
		if (!this.options.signTransaction) throw new Error("For automatic restore to work you must provide a signTransaction function when initializing your Client");
		account = account ?? await getAccount(this.options, this.server);
		const sentTransaction = await (await AssembledTransaction.buildFootprintRestoreTransaction({ ...this.options }, restorePreamble.transactionData, account)).signAndSend();
		if (!sentTransaction.getTransactionResponse) throw new AssembledTransaction.Errors.RestorationFailure(`The attempt at automatic restore failed. 
${JSON.stringify(sentTransaction)}`);
		return sentTransaction.getTransactionResponse;
	}
};
// node_modules/@stellar/stellar-sdk/lib/esm/contract/method_call.js
function buildMethodCall(spec, options, method, args, methodOptions) {
	return AssembledTransaction.build({
		method,
		args: args && spec.funcArgsToScVals(method, args),
		...options,
		...methodOptions,
		errorTypes: Object.fromEntries(spec.errorCases().map((c) => [c.value, { message: c.doc.toString() }])),
		parseResultXdr: (result) => spec.funcResToNative(method, result)
	});
}
// node_modules/@stellar/stellar-sdk/lib/esm/contract/client.js
var CONSTRUCTOR_FUNC = "__constructor";
var Client = class Client {
	constructor(spec, options) {
		this.spec = spec;
		this.options = options;
		if (options.server === void 0) {
			const { allowHttp, headers } = options;
			options.server = new RpcServer(options.rpcUrl, {
				allowHttp,
				headers
			});
		}
		const { methods } = clientMethodNames(this.spec.funcs().map((xdrFn) => xdrFn.name.toString()));
		methods.forEach((method, name) => {
			const assembleTransaction = (args, methodOptions) => buildMethodCall(spec, options, method, args, methodOptions);
			this[name] = spec.getFunc(method).inputs.length === 0 ? (opts) => assembleTransaction(void 0, opts) : assembleTransaction;
		});
	}
	spec;
	options;
	static async deploy(args, options) {
		const { wasmHash, externalRef, salt, format, fee, timeoutInSeconds, simulate, ...clientOptions } = options;
		if (!clientOptions.rpcUrl) throw new TypeError("options must contain rpcUrl");
		const { rpcUrl, allowHttp, headers } = clientOptions;
		const server = clientOptions.server ?? new RpcServer(rpcUrl, {
			allowHttp,
			headers
		});
		let executableOpts;
		let specWasmHash;
		if (externalRef !== void 0) {
			const ref = externalRef instanceof ContractExecutableExternalRef ? externalRef : new ContractExecutableExternalRef({
				executableOwner: (externalRef.owner instanceof Address ? externalRef.owner : new Address(externalRef.owner)).toScAddress(),
				tag: externalRef.tag
			});
			specWasmHash = await server.getExternalRefWasmHash(ref);
			executableOpts = { externalRef: ref };
		} else {
			specWasmHash = typeof wasmHash === "string" ? (format ?? "hex") === "base64" ? base64ToUint8Array(wasmHash) : hexToUint8Array(wasmHash) : wasmHash;
			executableOpts = { wasmHash: specWasmHash };
		}
		const spec = Spec.fromWasm(await server.getContractWasmByHash(specWasmHash));
		const operation = Operation.createCustomContract({
			address: new Address(options.address || options.publicKey),
			...executableOpts,
			salt,
			constructorArgs: args ? spec.funcArgsToScVals(CONSTRUCTOR_FUNC, args) : []
		});
		return AssembledTransaction.buildWithOp(operation, {
			fee,
			timeoutInSeconds,
			simulate,
			...clientOptions,
			contractId: "ignored",
			method: CONSTRUCTOR_FUNC,
			parseResultXdr: (result) => new Client(spec, {
				...clientOptions,
				contractId: Address.fromScVal(result).toString()
			})
		});
	}
	/**
	* Generates a Client instance from the provided ClientOptions and the contract's wasm hash.
	* The wasmHash can be provided in either hex or base64 format.
	*
	* @typeParam T - An interface describing the contract's methods, used to type
	* the returned client. Defaults to `unknown`, so calling without a type
	* argument yields a plain `Client` (backward compatible). Provide it to get
	* typed, autocompleted contract methods without code generation.
	*
	* @param wasmHash - The hash of the contract's wasm binary, in either hex or base64 format.
	* @param options - The ClientOptions object containing the necessary configuration, including the rpcUrl.
	* @param format - (optional) The format of the provided wasmHash, either "hex" or "base64". Defaults to "hex".
	* @returns A Promise that resolves to a Client instance.
	* @throws If the provided options object does not contain an rpcUrl.
	*
	* @example
	* ```ts
	* interface MyContract {
	*   increment: (opts?: MethodOptions) => Promise<AssembledTransaction<number>>;
	* }
	* const client = await contract.Client.fromWasmHash<MyContract>(hash, options);
	* const tx = await client.increment(); // typed
	* ```
	*/
	static async fromWasmHash(wasmHash, options, format = "hex") {
		if (!options || !options.rpcUrl) throw new TypeError("options must contain rpcUrl");
		const { rpcUrl, allowHttp, headers } = options;
		const wasm = await (options.server ?? new RpcServer(rpcUrl, {
			allowHttp,
			headers
		})).getContractWasmByHash(wasmHash, format);
		return Client.fromWasm(wasm, options);
	}
	/**
	* Generates a Client instance from the provided ClientOptions and the contract's wasm binary.
	*
	* @typeParam T - An interface describing the contract's methods, used to type
	* the returned client. Defaults to `unknown`, so calling without a type
	* argument yields a plain `Client` (backward compatible). Provide it to get
	* typed, autocompleted contract methods without code generation.
	*
	* @param wasm - The contract's wasm binary as a Uint8Array.
	* @param options - The ClientOptions object containing the necessary configuration.
	* @returns A Promise that resolves to a Client instance.
	* @throws If the contract spec cannot be obtained from the provided wasm binary.
	* @throws If the wasm binary has more than one `contractspecv0` section.
	*
	* @example
	* ```ts
	* interface MyContract {
	*   increment: (opts?: MethodOptions) => Promise<AssembledTransaction<number>>;
	* }
	* const client = await contract.Client.fromWasm<MyContract>(wasm, options);
	* const tx = await client.increment(); // typed
	* ```
	*/
	static async fromWasm(wasm, options) {
		const spec = await Spec.fromWasm(wasm);
		return new Client(spec, options);
	}
	/**
	* Generates a Client instance from the provided ClientOptions, which must include the contractId and rpcUrl.
	*
	* If the contract is a built-in Stellar Asset Contract (SAC), the embedded
	* SAC spec is used instead of downloading Wasm, since a SAC has no Wasm
	* executable on-chain.
	*
	* If the contract was created from a CAP-85 external executable reference,
	* the reference is resolved to a Wasm hash first (see
	* {@link rpc.Server.getExternalRefWasmHash}), then the spec is read from
	* that Wasm.
	*
	* @typeParam T - An interface describing the contract's methods, used to type
	* the returned client. Defaults to `unknown`, so calling without a type
	* argument yields a plain `Client` (backward compatible). Provide it to get
	* typed, autocompleted contract methods without code generation.
	*
	* @param options - The ClientOptions object containing the necessary configuration, including the contractId and rpcUrl.
	* @returns A Promise that resolves to a Client instance.
	* @throws If the provided options object does not contain both rpcUrl and contractId.
	*
	* @example
	* ```ts
	* interface MyContract {
	*   increment: (opts?: MethodOptions) => Promise<AssembledTransaction<number>>;
	* }
	* const client = await contract.Client.from<MyContract>(options);
	* const tx = await client.increment(); // typed
	* ```
	*
	* @example
	* ```ts
	* // Set a request timeout through your own rpc.Server
	* const client = await contract.Client.from({
	*   contractId,
	*   networkPassphrase,
	*   rpcUrl,
	*   server: new rpc.Server(rpcUrl, { timeout: 30_000 }),
	* });
	* ```
	*/
	static async from(options) {
		if (!options || !options.rpcUrl || !options.contractId) throw new TypeError("options must contain rpcUrl and contractId");
		const { rpcUrl, contractId, allowHttp, headers } = options;
		const server = options.server ?? new RpcServer(rpcUrl, {
			allowHttp,
			headers
		});
		const executable = (await server.getContractInstance(contractId)).executable;
		if (executable.type === "contractExecutableStellarAsset") {
			const { SAC_SPEC } = await import("./lib-sac-spec.mjs");
			return new Client(new Spec(SAC_SPEC), options);
		}
		const wasmHash = executable.type === "contractExecutableExternalRef" ? await server.getExternalRefWasmHash(executable.externalRef) : executable.wasmHash.value;
		const wasm = await server.getContractWasmByHash(wasmHash);
		return Client.fromWasm(wasm, options);
	}
	/**
	* Builds a call to a contract function by its on-chain name, as the
	* function's client method does. It also reaches a function that has no
	* client method because its name is reserved or shared.
	*
	* @typeParam T - The type of the function's decoded result.
	* @param client - The client of the contract to call.
	* @param name - The on-chain function name, such as `delete`, not `delete_`.
	* @param args - The function arguments by parameter name. `undefined` and
	*    `null` mean no arguments. They are never read as call options.
	* @param options - The call options, as for a client method.
	* @returns The assembled call, simulated unless `options.simulate` is
	*    `false`. Sign and send it for a write.
	* @throws If the contract has no function with this name, or if the name is
	*    `__constructor`.
	*
	* @example
	* ```ts
	* // `delete` and `delete_` both map to `delete_`, so neither has a method.
	* const tx = await contract.Client.invoke(client, "delete", { id: 7 });
	* await tx.signAndSend();
	* ```
	*/
	static async invoke(client, name, args, options) {
		if (name === CONSTRUCTOR_FUNC || !client.spec.funcs().some((fn) => fn.name.toString() === name)) throw new TypeError(`Contract ${client.options.contractId} has no method '${name}'`);
		return buildMethodCall(client.spec, client.options, name, args ?? {}, options);
	}
	txFromJson = (json) => {
		const { method, ...tx } = JSON.parse(json);
		return AssembledTransaction.fromJson({
			...this.options,
			method,
			parseResultXdr: (result) => this.spec.funcResToNative(method, result)
		}, tx);
	};
	/**
	* @deprecated Use {@link txFromJson} instead.
	*/
	txFromJSON = this.txFromJson;
	txFromXDR = (xdrBase64) => AssembledTransaction.fromXdr(this.options, xdrBase64, this.spec);
};
export { Client };
