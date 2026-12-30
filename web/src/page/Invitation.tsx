// Someone is asked for their address, and sends it back. Both pages fit on a phone.

import { useState } from 'preact/hooks';
import {
  answerPath,
  paidPeople,
  readAnswer,
  readInvitation,
  savedDraft,
  saveDraft,
  type Answer,
} from '../lib/draft';
import type { Signer } from '../lib/network';
import { CopyLink, wholeLink } from './CopyLink';
import { shortName } from './people';

/** The end of an address, large enough to be read aloud. */
const Tail = ({ address }: { address: string }) => (
  <p class="tail">
    <small>{address.slice(0, -4)}</small>
    <b>{address.slice(-4)}</b>
  </p>
);

export function Join({ text, onWallet }: { text: string; onWallet: () => Promise<Signer | null> }) {
  const invitation = readInvitation(text);
  const [address, setAddress] = useState<string | null>(null);
  if (!invitation) {
    return (
      <section class="person">
        <h1>This invitation is not complete</h1>
        <p>A part of the link was lost on the way. Ask for it again.</p>
      </section>
    );
  }
  const { title, name } = invitation;
  const path = address && answerPath({ ...invitation, address });
  const share = { title, text: `${name}, for ${title}`, url: path ? wholeLink(path) : '' };
  return (
    <section class="person">
      <p class="project">{title}</p>
      {!path ? (
        <>
          <h1>{shortName(name)}, where do you want your money?</h1>
          <p>
            Each time money comes in for {title}, a contract will send you your share by itself. It needs the
            address of a wallet that is yours.
          </p>
          <button class="main" onClick={async () => setAddress((await onWallet())?.address ?? null)}>
            Choose my wallet
          </button>
          <p class="hint">
            No wallet? The list has one for a try, made on this phone in a few seconds. You sign nothing now.
          </p>
        </>
      ) : (
        <>
          <h1>Send this answer back</h1>
          <p>To the person who wrote to you, the same way they did.</p>
          <div class="actions">
            <CopyLink path={path} main>
              Copy my answer
            </CopyLink>
            {'share' in navigator && (
              <button onClick={() => navigator.share(share).catch(() => undefined)}>Share</button>
            )}
          </div>
          <Tail address={address!} />
          <p>If they ask you, these are the last four letters of your address.</p>
          <p>
            <button class="link" onClick={() => setAddress(null)}>
              Choose another wallet
            </button>
          </p>
        </>
      )}
    </section>
  );
}

export function Answered({ text }: { text: string }) {
  const answer = readAnswer(text);
  const [isNoted, setIsNoted] = useState(false);
  if (!answer) {
    return (
      <section class="person">
        <h1>This answer is not complete</h1>
        <p>A part of the link was lost on the way. Ask for it again.</p>
      </section>
    );
  }
  const draft = savedDraft(answer.draft);
  const known = draft && paidPeople(draft)[answer.person];
  const isSamePerson = known?.name === answer.name;
  return (
    <section class="person">
      <p class="project">{answer.title}</p>
      <h1>{answer.name} answers</h1>
      <Tail address={answer.address} />
      {isNoted ? (
        <>
          <p class="good">Written next to their name.</p>
          <a class="button" href="#/new">
            Back to the list
          </a>
        </>
      ) : draft && isSamePerson ? (
        <>
          <p>
            Check the last four letters with them, by voice if you can. Money sent to a wrong address does not
            come back.
          </p>
          {known.address && known.address !== answer.address && (
            <p class="problem">
              You already have another address for them, which ends with {known.address.slice(-4)}.
            </p>
          )}
          <button
            class="main"
            onClick={() => {
              note(answer);
              setIsNoted(true);
            }}
          >
            Use this address
          </button>
        </>
      ) : (
        <p>
          The file is not in this browser. Copy this link, open the page where you prepared the file, and
          paste it next to {answer.name}.
        </p>
      )}
    </section>
  );
}

function note({ draft: id, person, address }: Answer) {
  const draft = savedDraft(id);
  const target = draft && paidPeople(draft)[person];
  if (!draft || !target) return;
  saveDraft({ ...draft, people: draft.people.map((one) => (one === target ? { ...one, address } : one)) });
}
