// Where each person wants their money. They answer an invitation, in their own time.

import { useEffect, useState } from 'preact/hooks';
import { standIns } from '../lib/compare';
import {
  addressIn,
  invitationPath,
  isAddress,
  paidPeople,
  planOf,
  savedDraft,
  type Draft,
} from '../lib/draft';
import type { Signer } from '../lib/network';
import type { OldReader } from '../lib/old';
import { isSame, Where } from './Adopt';
import { CopyLink, isOnlyHere } from './CopyLink';
import { shortAddress, type World } from './world';

interface Props {
  world: World;
  old: OldReader;
  file: Uint8Array;
  draft: Draft;
  change: (changes: Partial<Draft>) => void;
  onWallet: () => Promise<Signer | null>;
  onBack: () => void;
  onDone: (file: Uint8Array, alone: boolean) => void;
}

export function Addresses({ world, old, file, draft, change, onWallet, onBack, onDone }: Props) {
  const people = paidPeople(draft);
  const missing = people.filter(({ address }) => !address);
  const [problem, setProblem] = useState<string | null>(null);

  // An answer opened in another tab was written in the draft there.
  useEffect(() => {
    const update = () => {
      const latest = savedDraft(draft.id);
      if (latest) change({ people: latest.people });
    };
    window.addEventListener('storage', update);
    return () => window.removeEventListener('storage', update);
  }, [draft]);

  const setAddress = (line: number, address: string) =>
    change({
      people: draft.people.map((one) =>
        isSame(one.amount, people[line].amount) ? { ...one, address } : one,
      ),
    });
  const finish = (alone: boolean) => {
    const addresses = alone ? standIns(people.length) : people.map(({ address }) => address);
    const made = old.prepare(world.engine, file, planOf(draft, addresses));
    if (made.file && !made.refused) onDone(made.file, alone);
    else setProblem('The contract would refuse this file. Go back one step to see why.');
  };

  return (
    <section class="desk create adopt">
      <div class="paper addresses">
        <h2>Where does each person want their money?</h2>
        <ol>
          {people.map((person, line) => (
            <li key={line} class={person.address ? 'done' : ''}>
              <b>{person.name}</b>
              {person.address ? (
                <span class="known">
                  <code title={person.address}>{shortAddress(person.address)}</code>
                  <button class="link" onClick={() => setAddress(line, '')}>
                    Change
                  </button>
                </span>
              ) : (
                <Ask
                  name={person.name}
                  path={invitationPath({
                    draft: draft.id,
                    person: line,
                    name: person.name,
                    title: draft.title,
                  })}
                  onAddress={(address) => setAddress(line, address)}
                  onMe={async () => {
                    const me = await onWallet();
                    if (me) setAddress(line, me.address);
                  }}
                />
              )}
            </li>
          ))}
        </ol>
      </div>
      <aside class="rail">
        <Where step="addresses" />
        <h2>
          {missing.length === 0
            ? 'Every address is there'
            : missing.length === people.length
              ? 'Send each person their invitation'
              : `${missing.length} ${missing.length === 1 ? 'answer is' : 'answers are'} missing`}
        </h2>
        {missing.length > 0 && (
          <p>
            By message or by email. They open it on their phone, choose where to receive the money, and send
            you their answer. Nobody needs your file for that.
          </p>
        )}
        {missing.length < people.length && (
          <p>
            Before you go on, check the last four letters of each address with the person, by voice if you
            can.
          </p>
        )}
        {isOnlyHere && missing.length > 0 && (
          <p class="hint">This page runs on your computer, so these links only open here for now.</p>
        )}
        <div class="actions">
          <button class="main" disabled={missing.length > 0} onClick={() => finish(false)}>
            Go on with these addresses
          </button>
          <button onClick={onBack}>Back</button>
        </div>
        <p class="hint">You can close this page. What you did stays in this browser.</p>
        <div class="alone">
          <button onClick={() => finish(true)}>Try it alone first, with test accounts</button>
          <p class="hint">No address needed. You play everybody, with money that is worth nothing.</p>
        </div>
        {problem && <p class="problem">{problem}</p>}
      </aside>
    </section>
  );
}

interface AskProps {
  name: string;
  path: string;
  onAddress: (address: string) => void;
  onMe: () => void;
}

function Ask({ name, path, onAddress, onMe }: AskProps) {
  const [text, setText] = useState('');
  const isWrong = text.trim() !== '' && !addressIn(text);
  return (
    <span class="ask">
      <CopyLink path={path} who={name}>
        Copy the invitation
      </CopyLink>
      <input
        value={text}
        placeholder="Paste the answer here"
        aria-label={`Answer of ${name}`}
        aria-invalid={isWrong || undefined}
        spellcheck={false}
        onInput={(event) => {
          setText(event.currentTarget.value);
          const address = addressIn(event.currentTarget.value);
          if (address && isAddress(address)) onAddress(address);
        }}
      />
      <button class="link" onClick={onMe}>
        It is me
      </button>
      {isWrong && <small>This is neither an answer nor an address.</small>}
    </span>
  );
}
