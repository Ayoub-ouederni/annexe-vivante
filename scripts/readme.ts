// Keeps the addresses of the README equal to what is deployed.

import { readFile, writeFile } from 'node:fs/promises';
import type { Deployment } from '../web/src/lib/deployment';
import { EXPLORER } from '../web/src/lib/network';
import { root } from './terminal';

const START = '<!-- deployment: written by npm run deploy -->';
const END = '<!-- /deployment -->';

function table({ example, token, faucet, codeHash }: Deployment): string {
  const contract = (address: string) => `[\`${address}\`](${EXPLORER}/contract/${address})`;
  return [
    '| | |',
    '|---|---|',
    `| A schedule that has already lived | ${contract(example.address)} |`,
    `| ${token.code}, the test asset | ${contract(token.address)} |`,
    `| The faucet of this asset | ${contract(faucet)} |`,
    `| Hash of the code, [\`prebuilt/schedule.wasm\`](prebuilt/schedule.wasm) | \`${codeHash}\` |`,
    '',
    `Its story, one transaction at a time. The page shows it too, at \`http://localhost:4102/#/${example.address}\`.`,
    '',
    ...example.transactions.map(({ what, hash }, i) => `${i + 1}. [${what}](${EXPLORER}/tx/${hash})`),
  ].join('\n');
}

export async function writeReadme(deployment: Deployment): Promise<void> {
  const file = new URL('README.md', root);
  const [before, rest] = (await readFile(file, 'utf8')).split(START);
  const after = rest.split(END)[1];
  await writeFile(file, `${before}${START}\n${table(deployment)}\n${END}${after}`);
}
