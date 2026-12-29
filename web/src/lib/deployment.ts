// What is already on the test network. Written by scripts/deploy.ts.

export interface Deployment {
  createdAt: string;
  /** The code of the schedule contract, by hash: each schedule is a new address for it. */
  codeHash: string;
  /** The asset of the demonstration, without any value, and who hands it out. */
  token: { code: string; issuer: string; address: string };
  faucet: string;
  /** A schedule that has lived already, to be read without any account. */
  example: { address: string; transactions: { what: string; hash: string }[] };
}
