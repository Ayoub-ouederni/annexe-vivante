// Any schedule of the network, by its address. Anyone can read it. To act, connect a wallet.

import { useMemo, useState } from 'preact/hooks';
import type { Signer } from '../lib/network';
import { fromBase64 } from '../lib/bytes';
import { Schedule } from '../lib/schedule';
import { openSession, type SavedSession, type Transaction } from '../lib/session';
import { Desk, type Hands } from './Desk';
import { Headline } from './Headline';
import { savedSession, saveSession } from './sessions';
import type { World } from './world';

interface Props {
  world: World;
  address: string;
  wallet: Signer | null;
}

export function Shared({ world, address, wallet }: Props) {
  const [saved, setSaved] = useState<SavedSession | null>(() => savedSession(address));
  const [done, setDone] = useState<Transaction[]>(() =>
    address === world.deployment.example.address ? world.deployment.example.transactions : [],
  );
  const schedule = useMemo(() => new Schedule(world.network, address), [world, address]);
  const hands: Hands = useMemo(() => {
    if (wallet) return { signers: [wallet], anyone: wallet, buyer: wallet };
    if (!saved) return { signers: [], anyone: null, buyer: null };
    const { people, buyer } = openSession(world.network, saved);
    const signers = [...new Map(people.map((person) => [person.address, person])).values()];
    return { signers, anyone: buyer, buyer };
  }, [world, wallet, saved?.schedule]);
  const [title, setTitle] = useState(saved?.title);
  const [copied, setCopied] = useState(false);
  const file = useMemo(() => (saved ? fromBase64(saved.file) : undefined), [saved?.file]);

  return (
    <>
      <Headline title={title ?? 'A signed schedule'} />
      <p class="where">
        <span>
          Money sent to this address is shared by the file: <code>{address}</code>
        </span>
        <button
          class="link"
          onClick={async () => {
            await navigator.clipboard.writeText(address);
            setCopied(true);
          }}
        >
          {copied ? 'Copied' : 'Copy'}
        </button>
      </p>
      <Desk
        world={world}
        schedule={schedule}
        hands={hands}
        file={file}
        title={title ?? 'schedule'}
        onTitle={setTitle}
        story={false}
        transactions={saved?.transactions ?? done}
        onTransaction={(transaction) => {
          setDone((now) => [...now, transaction]);
          setSaved((now) => {
            if (!now) return now;
            const next = { ...now, transactions: [...now.transactions, transaction] };
            saveSession(next);
            return next;
          });
        }}
      />
    </>
  );
}
