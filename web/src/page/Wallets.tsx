// Which wallet to use.

import { useEffect, useRef, useState } from 'preact/hooks';
import type { Signer } from '../lib/network';
import { makePocket, savedPocket } from '../lib/pocket';
import type { World } from './world';

type Wallet = Awaited<ReturnType<typeof import('./wallet').listWallets>>[number];

interface Props {
  world: World | null;
  onAnswer: (signer: Signer | null) => void;
}

const POCKET = 'pocket';

export function Wallets({ world, onAnswer }: Props) {
  const box = useRef<HTMLDialogElement>(null);
  const [wallets, setWallets] = useState<Wallet[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    box.current!.showModal();
    import('./wallet')
      .then(({ listWallets }) => listWallets())
      .then(setWallets, () => setProblem('The list of wallets could not be loaded.'));
  }, []);

  const open = async ({ id, name }: Wallet) => {
    setBusy(id);
    setProblem(null);
    try {
      const { openWallet } = await import('./wallet');
      onAnswer(await openWallet(id));
    } catch (error) {
      console.warn(error);
      setProblem((error as Error)?.message || `${name} did not answer.`);
      setBusy(null);
    }
  };

  const openPocket = async () => {
    setBusy(POCKET);
    setProblem(null);
    try {
      onAnswer(await makePocket(world!.network, world!.deployment));
    } catch (error) {
      console.warn(error);
      setProblem('The test network did not open the account. Try again in a moment.');
      setBusy(null);
    }
  };

  return (
    <dialog ref={box} class="wallets" aria-labelledby="wallets" onClose={() => onAnswer(null)}>
      <h2 id="wallets">Connect a wallet</h2>
      <p>It must be on the test network. Money on the real network is never touched.</p>
      {problem && <p class="problem">{problem}</p>}
      {!wallets && !problem && <p class="hint">Looking for wallets in this browser</p>}
      <ul>
        {wallets?.map((wallet) => (
          <li key={wallet.id}>
            {wallet.isAvailable ? (
              <button disabled={busy !== null} onClick={() => open(wallet)}>
                {wallet.name}
                <span>
                  {busy === wallet.id
                    ? 'Answer in the wallet'
                    : wallet.onItsSite
                      ? 'Opens its website'
                      : 'Ready'}
                </span>
              </button>
            ) : (
              <a href={wallet.url} target="_blank" rel="noreferrer">
                {wallet.name}
                <span>Not installed</span>
              </a>
            )}
          </li>
        ))}
        {world && (
          <li>
            <button disabled={busy !== null} onClick={openPocket}>
              A test wallet, in this browser
              <span>
                {busy === POCKET ? 'Opening an account' : savedPocket() ? 'Yours' : 'Nothing to install'}
              </span>
            </button>
          </li>
        )}
      </ul>
      <p class="hint">
        The test wallet is for a try. Its key stays in this browser, and its money is worth nothing.
      </p>
      <button class="link" onClick={() => box.current!.close()}>
        Close
      </button>
    </dialog>
  );
}
