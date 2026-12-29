// The film: a story anyone can play in a few minutes, with accounts made for the occasion.

import { useMemo, useState } from 'preact/hooks';
import { createSession, filmPlot, openSession, type SavedSession, type Step } from '../lib/session';
import { Desk, type Hands } from './Desk';
import { Progress } from './Progress';
import { forgetFilm, savedFilm, saveSession } from './sessions';
import type { World } from './world';

const NOBODY: Hands = { signers: [], anyone: null, buyer: null };

export function Film({ world }: { world: World }) {
  const [saved, setSaved] = useState<SavedSession | null>(savedFilm);
  const [step, setStep] = useState<Step | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const session = useMemo(() => saved && openSession(world.network, saved), [world, saved?.schedule]);
  const hands: Hands = useMemo(() => {
    if (!session) return NOBODY;
    const signers = [...new Map(session.people.map((person) => [person.address, person])).values()];
    return { signers, anyone: session.buyer, buyer: session.buyer };
  }, [session]);

  const begin = async () => {
    setProblem(null);
    setStep('accounts');
    try {
      const made = await createSession(world, filmPlot(world.film), setStep);
      saveSession(made, true);
      setSaved(made);
    } catch (error) {
      console.warn(error);
      setProblem(
        'The test network did not answer. Everything about the sheet still works here. Try again in a moment.',
      );
    }
    setStep(null);
  };

  const start = step ? (
    <>
      <h2>Making your copy</h2>
      <Progress step={step} />
      <p class="hint">
        Each step is a real transaction, and takes about five seconds. Meanwhile, look at the sheet.
      </p>
    </>
  ) : (
    <>
      <h2>Five people wait for their share of a film</h2>
      <p>
        Usually, one of them keeps the spreadsheet, and the others have to trust it. Here they all sign the
        file, and a contract opens it and pays them.
      </p>
      {problem && <p class="problem">{problem}</p>}
      <div class="actions">
        <button class="main" onClick={begin}>
          Play with your own copy
        </button>
      </div>
      <p class="hint">
        Takes 25 seconds. You get a contract and six accounts on Stellar's test network, with play money. No
        wallet, no sign-up.
      </p>
      <p>
        <a href={`#/${world.deployment.example.address}`}>Or look at a film that has been paid already</a>
      </p>
    </>
  );

  return (
    <>
      <Desk
        key={saved?.schedule ?? 'start'}
        world={world}
        schedule={session?.schedule ?? null}
        hands={hands}
        file={session?.file ?? world.film}
        title="The Long Shore"
        story
        start={start}
        transactions={saved?.transactions ?? []}
        onTransaction={(transaction) =>
          setSaved((now) => {
            const next = { ...now!, transactions: [...now!.transactions, transaction] };
            saveSession(next, true);
            return next;
          })
        }
      />
      {session && (
        <p class="after">
          <a href={`#/${session.schedule.address}`}>Link to this schedule, for anyone to read</a>
          <button
            class="link"
            onClick={() => {
              forgetFilm();
              setSaved(null);
            }}
          >
            Start again with a new copy
          </button>
        </p>
      )}
    </>
  );
}
