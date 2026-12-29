// Copies the description of the contract from its code to the TypeScript library.
import { readFile, writeFile } from 'node:fs/promises';
import { contract } from '@stellar/stellar-sdk';

const wasm = await readFile('prebuilt/schedule.wasm');
const { entries } = contract.Spec.fromWasm(wasm);
const lines = entries.map((entry) => `  ${JSON.stringify(entry.toXdr('base64'))}`);
await writeFile('web/src/lib/schedule.spec.json', `[\n${lines.join(',\n')}\n]\n`);
