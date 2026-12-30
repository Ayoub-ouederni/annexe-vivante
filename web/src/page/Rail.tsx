// What to do next, beside the sheet.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import { formatAmount, formatChange, formatNumber, ONE, parseAmount } from '../lib/amounts';
import { toHex } from '../lib/bytes';
import { wrongAmount } from '../lib/compare';
import type { Comparison, Reading, Refusal } from '../lib/engine';
import { EXPLORER, type Signer } from '../lib/network';
import { explainCode, type Payee, type Schedule } from '../lib/schedule';
import { CHEATS, isFilm } from '../lib/cheats';
import { reasonText, totalOf } from '../lib/reasons';
import type { Case, Trouble, Waiting } from './case';
import type { Actions, Draft, Hands, Payday } from './Desk';
import { listNames, shortName } from './people';
import { Strip } from './Strip';
import type { Forecast } from './verdict';

interface Props {
  schedule: Schedule | null;
  known: Case | null;
  trouble: Trouble | null;
  hands: Hands;
  busy: string | null;
  problem: string | null;
  payday: Payday | null;
  story: boolean;
  title: string;
  start?: ComponentChildren;
  actions: Actions;
  keeper: Signer | null;
  nameOf: (address: string) => string;
  signerFor: (address: string) => Signer | undefined;
  reading: Reading;
  waiting?: Waiting;
  draft: Draft | null;
  expected: Forecast | null;
  total: bigint;
}

export function Rail(props: Props) {
  const { schedule, known, trouble, busy, problem, draft, waiting } = props;
  const status = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (problem) status.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }, [problem]);
  // After a click low on the page, the answer may be above what is seen.
  const box = useRef<HTMLElement>(null);
  const stage = [
    draft?.name,
    Boolean(draft?.refused),
    waiting && toHex(waiting.hash),
    known?.active?.number,
    props.payday?.amount,
  ].join();
  const last = useRef(stage);
  useEffect(() => {
    if (last.current === stage) return;
    last.current = stage;
    const { top } = box.current!.getBoundingClientRect();
    if (top < 0) window.scrollBy({ top: top - 24, behavior: 'smooth' });
  }, [stage]);
  let content: ComponentChildren;
  if (draft) content = <Change {...props} draft={draft} />;
  else if (!schedule) content = <Start {...props} />;
  else if (!known) content = <Connecting trouble={trouble} sheet />;
  else if (waiting) content = <ToSign {...props} known={known} waiting={waiting} />;
  else if (known.active) content = <Running {...props} known={known} />;
  else content = <Connecting trouble={null} empty />;
  return (
    <aside class={`rail ${busy ? 'busy' : ''}`} ref={box}>
      <div class="news" role="status" ref={status}>
        {busy && (
          <p class="working">
            {busy}
            <span aria-hidden="true">about 5 seconds</span>
          </p>
        )}
        {problem && <p class="problem">{problem}</p>}
        {!busy && trouble === 'unreachable' && known && (
          <p class="problem">The test network does not answer. What you see may be a little old.</p>
        )}
      </div>
      <fieldset disabled={Boolean(busy)}>{content}</fieldset>
    </aside>
  );
}

const Start = ({ start, ...props }: Props) => (
  <>
    <section>{start}</section>
    <TryToCheat {...props} />
  </>
);

/** Until the contract has answered. */
export const Connecting = ({
  trouble,
  sheet = false,
  empty = false,
}: {
  trouble: Trouble | null;
  /** A sheet is shown in the meantime. */
  sheet?: boolean;
  /** The contract holds no file. */
  empty?: boolean;
}) => {
  if (empty) return <p>Nobody has proposed a file to this contract yet.</p>;
  if (trouble === 'unreachable') {
    return (
      <>
        <h2>The test network does not answer</h2>
        <p>
          The page keeps trying.
          {sheet &&
            " Meanwhile, everything about the sheet still works: this page runs the contract's own code. Click a cell and change it."}
        </p>
      </>
    );
  }
  if (trouble) {
    return (
      <>
        <h2>No schedule at this address</h2>
        <p>Check the link, or start from the film.</p>
        <a class="button" href="#/">
          Open the film
        </a>
      </>
    );
  }
  return <p class="working">Reading the contract</p>;
};

function ToSign({
  known,
  waiting,
  hands,
  actions,
  nameOf,
  signerFor,
  expected,
  total,
  story,
  reading,
}: Props & {
  known: Case;
  waiting: Waiting;
}) {
  const { proposal } = waiting;
  const missing = proposal.review.must_sign.filter((address) => !proposal.signed.includes(address));
  const mine = missing.map(signerFor).filter((signer): signer is Signer => Boolean(signer));
  const names = (addresses: string[]) => listNames(addresses.map((address) => shortName(nameOf(address))));
  const buttons = (
    <div class="actions">
      {mine.length > 0 && (
        <button class="main" onClick={() => actions.sign(waiting, mine)}>
          {mine.length === 1 ? `Sign as ${names([mine[0].address])}` : `Sign as all ${mine.length}`}
        </button>
      )}
      {known.active && signerFor(proposal.proposer) && (
        <button onClick={() => actions.withdraw(waiting)}>Withdraw it</button>
      )}
    </div>
  );
  if (!known.active) {
    return (
      <>
        <h2>{story ? 'Everyone signs the same file' : 'Waiting for signatures'}</h2>
        <p>
          {story ? 'Maya keeps the spreadsheet. She sent it to the contract, which' : 'The contract'}{' '}
          calculated its {proposal.review.formulas} formulas again and found the same results as the
          spreadsheet.
        </p>
        <p>
          {names(missing)} still {missing.length === 1 ? 'has' : 'have'} to sign. What they sign is the
          fingerprint of the whole file: one letter more, and it is another file.
        </p>
        {buttons}
        {mine.length === 0 && <NoHands hands={hands} signed={proposal.signed} />}
      </>
    );
  }
  const comparison = expected && 'comparison' in expected ? expected.comparison : null;
  return (
    <>
      <h2>Waiting for {names(missing)}</h2>
      {comparison && <Effects comparison={comparison} total={total} nameOf={nameOf} />}
      <p>
        Version {known.active.number} keeps paying until{' '}
        {missing.length === 1 ? 'this person signs' : 'they sign'}.
      </p>
      {buttons}
      {mine.length === 0 && <NoHands hands={hands} signed={proposal.signed} />}
      {reading.refused && <p class="problem">{reasonText(reading.refused)}</p>}
    </>
  );
}

function NoHands({ hands, signed }: { hands: Hands; signed: string[] }) {
  if (hands.signers.some(({ address }) => signed.includes(address))) {
    return <p class="hint">You have signed. The others open the link of this page with their own wallet.</p>;
  }
  return (
    <p class="hint">
      {hands.anyone
        ? 'Your wallet is not one of these people.'
        : 'Only these people can sign, each with their own wallet.'}
    </p>
  );
}

function Effects({
  comparison,
  total,
  nameOf,
}: {
  comparison: Comparison;
  total: bigint;
  nameOf: (address: string) => string;
}) {
  const moved = comparison.effects.filter(({ before, after }) => before !== after);
  return (
    <>
      <ul class="cells">
        {comparison.changes.slice(0, 4).map(({ cell, before, after }) => (
          <li key={cell}>
            <b>{cell}</b> {before ? <s>{formatNumber(before)}</s> : <i>empty</i>}{' '}
            <span>{formatNumber(after) || 'empty'}</span>
          </li>
        ))}
        {comparison.changeCount > 4 && <li>and {comparison.changeCount - 4} more</li>}
      </ul>
      {moved.length > 0 ? (
        <table class="effects">
          <caption>For a total of {formatAmount(total)}</caption>
          <tbody>
            {moved.map(({ address, before, after }) => (
              <tr key={address}>
                <th>{shortName(nameOf(address))}</th>
                <td>{formatAmount(after)}</td>
                <td class={after < before ? 'less' : 'more'}>{formatChange(after - before)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        comparison.mustSign.length > 0 && (
          <p>
            <strong>Nobody loses anything today.</strong> But the calculation behind their amount is no longer
            the same, so they have a say.
          </p>
        )
      )}
    </>
  );
}

function Change({
  draft,
  expected,
  actions,
  keeper,
  known,
  nameOf,
  total,
  schedule,
}: Props & { draft: Draft }) {
  const back = (
    <button onClick={actions.discard}>
      {known?.active ? `Back to version ${known.active.number}` : 'Back'}
    </button>
  );
  if (draft.refused) {
    return (
      <>
        <h2 class="stamp">Refused</h2>
        <Reason refusal={draft.refused.refusal} />
        <p>
          The refusal is written on the ledger, with the name of the cell.{' '}
          <a href={`${EXPLORER}/tx/${draft.refused.hash}`} target="_blank" rel="noreferrer">
            Open the transaction
          </a>
        </p>
        <div class="actions">{back}</div>
      </>
    );
  }
  const names = (addresses: string[]) => listNames(addresses.map((address) => shortName(nameOf(address))));
  const others = (list: string[]) => list.filter((address) => address !== keeper?.address);
  const canSend = schedule && known?.active && keeper && expected?.kind !== 'same';
  return (
    <>
      <h2>{draft.name}</h2>
      {draft.about && <p>{draft.about}</p>}
      {expected?.kind === 'refused' && (
        <>
          <p>The contract will refuse:</p>
          <Reason refusal={expected.refusal} />
        </>
      )}
      {expected && 'comparison' in expected && (
        <>
          <Effects comparison={expected.comparison} total={total} nameOf={nameOf} />
          <p>
            {expected.kind === 'active'
              ? 'Nobody’s calculation changes, so nobody has to sign.'
              : others(expected.comparison.mustSign).length > 0
                ? `The contract will ask ${names(others(expected.comparison.mustSign))} to sign.`
                : 'Only your own calculation changes.'}
          </p>
        </>
      )}
      {expected?.kind === 'same' && <p>This file says the same thing as the active version.</p>}
      <div class="actions">
        {canSend && (
          <button class="main" onClick={actions.send}>
            Send it to the contract
          </button>
        )}
        {back}
      </div>
      <p class="hint">
        {canSend
          ? 'This forecast comes from the contract’s own code, running in this page.'
          : 'This answer comes from the contract’s own code, running in this page.'}
      </p>
    </>
  );
}

const Reason = ({ refusal }: { refusal: Refusal }) => (
  <div class="reason">
    {refusal.cell && <b>{refusal.cell}</b>}
    <p>{reasonText(refusal)}</p>
    {refusal.reason === 'value_forged' && (
      <dl>
        <dt>In the file</dt>
        <dd>{formatNumber(refusal.found)}</dd>
        <dt>By the formula</dt>
        <dd>{formatNumber(refusal.expected)}</dd>
      </dl>
    )}
    {refusal.reason === 'pays_too_much' && (
      <dl>
        <dt>Promised</dt>
        <dd>{formatNumber(refusal.found)}</dd>
        <dt>Received</dt>
        <dd>{totalOf(refusal.expected)}</dd>
      </dl>
    )}
    <code>{refusal.reason}</code>
  </div>
);

function Running(props: Props & { known: Case }) {
  const { known, reading, hands, actions, payday, story, keeper, nameOf, signerFor } = props;
  const { status } = known;
  const held = status.payees.filter((payee) => payee.held > 0n);
  const toClaim = held.map(({ address }) => signerFor(address)).filter((one): one is Signer => Boolean(one));
  const called = (payees: Payee[]) => listNames(payees.map(({ address }) => shortName(nameOf(address))));
  const got = (payee: Payee) => payee.paid + payee.held;
  const ahead = status.problem === null ? status.payees.filter((payee) => got(payee) > payee.due) : [];
  const isOwed = status.payees.some((payee) => got(payee) < payee.due);
  const round = status.received === 0n ? 0 : status.received === 18_400n * ONE ? 1 : 2;
  const [typed, setTyped] = useState<string | null>(null);
  const amount = typed ?? (round === 0 ? '18,400' : '10,000');
  const units = parseAmount(amount);
  const late = payday?.cuts.filter((cut) => cut.held).map((cut) => shortName(cut.name)) ?? [];
  const investors = payday?.cuts.find((cut) => cut.name === 'Investors');

  return (
    <>
      {status.problem !== null && (
        <p class="problem">
          {explainCode(status.problem)} {reading.refused?.cell && `See ${reading.refused.cell}. `}
          Until this is corrected, that line may get nothing. The others are paid.
        </p>
      )}
      {payday && (
        <section>
          <h2>{formatAmount(payday.amount)} shared</h2>
          <Strip cuts={payday.cuts} />
          {late.length > 0 && round === 1 && (
            <p>
              {listNames(late)} {late.length === 1 ? 'has' : 'have'} no account in this currency yet. The
              contract keeps their share in their name, and nobody else has to wait.
            </p>
          )}
          {story && round === 2 && investors?.amount === 0n && (
            <p>
              <strong>The investors get nothing more.</strong> Their 14,400 came back with the first payment.
              The sheet works on the total since the beginning, so nobody is paid back twice.
            </p>
          )}
        </section>
      )}
      <section>
        {!payday && (
          <h2>
            {status.received === 0n
              ? `Version ${known.active!.number} is active`
              : `${formatAmount(status.received)} received so far`}
          </h2>
        )}
        {ahead.length > 0 && status.available === 0n && (
          <p>
            {called(ahead)} already received more than version{'\u00a0'}
            {known.active!.number} gives. Nothing is taken back: the next payments make up the difference.
          </p>
        )}
        {status.received === 0n && (
          <p>
            {story
              ? 'From now on nobody runs the money, not even Maya. A buyer pays for the film, straight to the contract.'
              : 'Money sent to the address of this contract is shared by the file.'}
          </p>
        )}
        {hands.buyer ? (
          <form
            class="pay"
            onSubmit={(event) => {
              event.preventDefault();
              if (!units) return;
              actions.pay(units);
              setTyped(null);
            }}
          >
            <label for="amount">{payday ? 'And if more comes in?' : 'Amount'}</label>
            <input
              id="amount"
              inputMode="decimal"
              autocomplete="off"
              value={amount}
              onInput={(event) => setTyped(event.currentTarget.value)}
            />
            <button class={round < 2 || !story ? 'main' : ''} disabled={!units}>
              Pay {units ? formatAmount(units) : ''}
            </button>
            {!units && amount.trim() && (
              <p class="problem">{wrongAmount(amount) || 'Type an amount above zero.'}</p>
            )}
          </form>
        ) : (
          <p class="hint">Connect a wallet to pay into it, or send money to its address from anywhere.</p>
        )}
        {status.available > 0n && isOwed && hands.anyone && (
          <div class="actions">
            <button onClick={actions.share}>Share the {formatAmount(status.available)} waiting</button>
          </div>
        )}
        {status.available >= ONE && !isOwed && status.problem === null && (
          <p class="hint">
            {formatAmount(status.available)} stay in the contract: the sheet gives them to nobody. A new
            version can.
          </p>
        )}
      </section>
      {held.length > 0 && (
        <section>
          {held.map((payee) => (
            <div class="held" key={payee.address}>
              <span>
                <b>{formatAmount(payee.held)}</b> held for {shortName(nameOf(payee.address))}
              </span>
              {toClaim.some(({ address }) => address === payee.address) && (
                <button onClick={() => actions.claim(signerFor(payee.address)!)}>
                  Claim as {shortName(nameOf(payee.address))}
                </button>
              )}
            </div>
          ))}
        </section>
      )}
      {keeper && <TryToCheat {...props} />}
    </>
  );
}

function TryToCheat({ story, reading, actions, schedule }: Props) {
  const [over, setOver] = useState(false);
  const film = story && isFilm(reading);
  return (
    <section
      class={`cheat ${over ? 'over' : ''}`}
      onDragOver={(event) => {
        event.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        setOver(false);
        const file = event.dataTransfer?.files[0];
        if (file) actions.drop(file);
      }}
    >
      <h2>{!film ? 'Propose a new version' : schedule ? 'Now try to cheat' : 'Or try to cheat right now'}</h2>
      <p>
        {film ? 'You are Maya, and the spreadsheet is yours. ' : ''}Click a cell of the sheet and change it
        {film ? ', pick a trick,' : ''} or drop a file here.
      </p>
      {film && (
        <ul class="cheats">
          {CHEATS.map((cheat) => (
            <li key={cheat.name}>
              <button title={cheat.about} onClick={() => actions.cheat(cheat)}>
                {cheat.name}
              </button>
            </li>
          ))}
        </ul>
      )}
      <label class="pick">
        Choose an .xlsx file
        <input
          type="file"
          accept=".xlsx"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = '';
            if (file) actions.drop(file);
          }}
        />
      </label>
    </section>
  );
}
