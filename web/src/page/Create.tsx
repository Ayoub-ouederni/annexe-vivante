// From one's own .xlsx file to a contract.

import { useEffect, useMemo, useState } from 'preact/hooks';
import { fromHex } from '../lib/bytes';
import { locate, type Position } from '../lib/cells';
import { fileOf, forgetDraft, newDraft, savedDraft, saveDraft, type Draft } from '../lib/draft';
import type { Refusal } from '../lib/engine';
import { Rejected, type Signer } from '../lib/network';
import type { OldGrid, OldReader } from '../lib/old';
import { explainCode, Schedule } from '../lib/schedule';
import { createSession, type Step } from '../lib/session';
import { testDollars } from '../lib/token';
import { reasonText } from '../lib/reasons';
import { Adopt } from './Adopt';
import { barKey, FormulaBar } from './FormulaBar';
import { shortName } from './people';
import { Progress } from './Progress';
import { saveSession } from './sessions';
import { Sheet, SheetTabs } from './Sheet';
import { Unreadable } from './Unreadable';
import { loadFile, loadOldReader, type World } from './world';

interface Props {
  world: World;
  wallet: Signer | null;
  onWallet: () => Promise<Signer | null>;
}

interface Adoption {
  old: OldReader;
  grid: OldGrid;
  draft: Draft;
}

interface Opened {
  name: string;
  bytes: Uint8Array;
  /** The addresses in it belong to nobody: only test accounts can use it. */
  alone?: boolean;
  /** The old file it was made from. */
  draft?: Draft;
}

const NOT_MADE_FOR_US = ['total_missing', 'table_missing'];
const EMPTY: Position = { sheet: 0, row: 1, column: 1 };

export function Create({ world, wallet, onWallet }: Props) {
  const { engine, network, deployment } = world;
  const [file, setFile] = useState<Opened | null>(null);
  const [adoption, setAdoption] = useState<Adoption | null>(null);
  const [draft, setDraft] = useState(() => savedDraft());
  const [title, setTitle] = useState('');
  const [currency, setCurrency] = useState('demo');
  const [selected, setSelected] = useState<Position>(EMPTY);
  const [step, setStep] = useState<Step | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // A contract whose first file was not sent, because the wallet said no the second time.
  const [unused, setUnused] = useState<{ schedule: Schedule; made: string } | null>(null);
  const reading = useMemo(() => file && engine.read(file.bytes), [engine, file]);
  const { schedule, refused, grid } = reading ?? {};
  // Everything that is wrong, not only what comes first.
  const [problems, setProblems] = useState<Refusal[]>([]);
  useEffect(() => {
    setProblems([]);
    if (!file || !refused) return;
    let isLatest = true;
    loadOldReader().then(
      (old) => isLatest && setProblems(old.problems(engine, file.bytes)),
      (error) => console.warn(error),
    );
    return () => void (isLatest = false);
  }, [file, refused]);

  /** `false` if it cannot be read at all. */
  const adopt = async (draft: Draft): Promise<boolean> => {
    const old = await loadOldReader();
    const grid = old.grid(fileOf(draft));
    if ('refused' in grid) return false;
    saveDraft(draft);
    setAdoption({ old, grid, draft });
    return true;
  };
  /** A file that nobody made for a contract is prepared first. */
  const take = async (name: string, bytes: Uint8Array) => {
    setProblem(null);
    const { refused } = engine.read(bytes);
    const isOld =
      refused &&
      (await loadOldReader()).problems(engine, bytes).some(({ reason }) => NOT_MADE_FOR_US.includes(reason));
    if (!isOld || !(await adopt(newDraft(name, bytes)))) open(name, bytes);
  };
  const takeFile = async (chosen: File | undefined) => {
    if (chosen) await take(chosen.name, new Uint8Array(await chosen.arrayBuffer()));
  };

  const open = (name: string, bytes: Uint8Array) => {
    const read = engine.read(bytes);
    const place = read.refused && read.grid && locate(read.grid, read.refused);
    setFile({ name, bytes });
    setSelected(place || EMPTY);
    setTitle((now) => now || name.replace(/\.xlsx$/i, '').replace(/[-_]+/g, ' '));
    setProblem(null);
  };
  const openTemplate = async (name: string) => take(name, await loadFile(name));

  const work = async (doIt: () => Promise<string>) => {
    setProblem(null);
    setStep('accounts');
    try {
      const address = await doIt();
      if (file?.draft) forgetDraft(file.draft);
      location.hash = `#/${address}`;
    } catch (error) {
      console.warn(error);
      const { code, message } = error as Rejected;
      setProblem(code ? explainCode(code) : message || 'The wallet did not answer.');
      setStep(null);
    }
  };

  const withTestAccounts = () =>
    work(async () => {
      const made = await createSession(world, { title, file: file!.bytes, keeper: 0 }, setStep);
      saveSession(made);
      return made.schedule;
    });

  const withWallet = () =>
    work(async () => {
      const signer = wallet ?? (await onWallet());
      if (!signer) throw new Error('No wallet is connected.');
      if (!(await network.exists(signer.address))) await network.fund(signer.address);
      setStep('contract');
      const options = {
        codeHash: fromHex(deployment.codeHash),
        owner: signer.address,
        token: currency === 'usdc' ? testDollars.address : deployment.token.address,
        title,
      };
      const made = JSON.stringify(options);
      const schedule =
        unused?.made === made ? unused.schedule : (await Schedule.deploy(network, signer, options)).value;
      setUnused({ schedule, made });
      setStep('file');
      await schedule.propose(signer, file!.bytes);
      return schedule.address;
    });

  if (adoption) {
    const { draft } = adoption;
    const leave = () => {
      setAdoption(null);
      setDraft(null);
    };
    return (
      <Adopt
        key={draft.id}
        {...{ world, onWallet, ...adoption }}
        onDraft={(draft) => setAdoption({ ...adoption, draft })}
        onLeave={leave}
        onDone={(bytes, alone) => {
          setAdoption(null);
          setFile({ name: draft.fileName, bytes, alone, draft });
          setSelected(EMPTY);
          setTitle(draft.title);
          setProblem(null);
          scrollTo({ top: 0 });
        }}
      />
    );
  }
  if (!file || !reading) {
    return (
      <section class="create empty">
        <label
          class="drop"
          onDragOver={(event) => event.preventDefault()}
          onDrop={(event) => {
            event.preventDefault();
            void takeFile(event.dataTransfer?.files[0]);
          }}
        >
          <b>Drop your .xlsx file here</b>
          <span>or choose it. It is read in this page and sent nowhere.</span>
          <input
            type="file"
            accept=".xlsx,.xlsm"
            onChange={(event) => void takeFile(event.currentTarget.files?.[0])}
          />
        </label>
        <div class="needs">
          {draft ? (
            <>
              <h2>You were preparing “{draft.title}”</h2>
              <div class="actions">
                <button class="main" onClick={() => adopt(draft)}>
                  Go on
                </button>
                <button
                  onClick={() => {
                    forgetDraft(draft);
                    setDraft(null);
                  }}
                >
                  Forget it
                </button>
              </div>
            </>
          ) : (
            <>
              <h2>Any sheet that shares money will do</h2>
              <p>
                The page asks where the money comes in and who gets paid. Then it prepares a new file, and
                shows that everyone gets the same as in yours. Your own file does not change.
              </p>
              <p>In Google Sheets: File, Download, Microsoft Excel.</p>
              <p>No file at hand?</p>
              <div class="actions">
                <button onClick={() => openTemplate('old-label.xlsx')}>
                  Try with the old sheet of a label
                </button>
              </div>
              <p>Or start from a sheet made for this:</p>
              <div class="actions">
                <button onClick={() => openTemplate('template-film.xlsx')}>Film, investors first</button>
                <button onClick={() => openTemplate('template-label.xlsx')}>
                  Record label, several releases
                </button>
              </div>
            </>
          )}
        </div>
      </section>
    );
  }

  const others = problems.filter(
    (one) => !(one.reason === refused?.reason && one.cell === refused.cell && one.sheet === refused.sheet),
  );
  const cell = grid?.cells.find(
    ({ sheet, row, column }) =>
      sheet === selected.sheet && row === selected.row && column === selected.column,
  );
  return (
    <section class="desk create">
      <div class={`paper ${refused ? 'refused' : ''}`}>
        {grid ? (
          <>
            <FormulaBar
              key={barKey(selected, cell)}
              cell={cell}
              at={selected}
              onEdit={(text, forged) => {
                const bytes = engine.edit(file.bytes, [{ ...selected, text, forged }]);
                if (bytes) setFile({ ...file, bytes });
              }}
            />
            <Sheet reading={reading} selected={selected} onSelect={setSelected} refusal={refused} />
            <SheetTabs
              sheets={grid.sheets}
              shown={selected.sheet}
              onShow={(sheet) => setSelected({ sheet, row: 1, column: 1 })}
            />
          </>
        ) : (
          <Unreadable refusal={refused!} />
        )}
      </div>
      <aside class="rail">
        {step ? (
          <>
            <h2>Creating the contract</h2>
            <Progress step={step} />
          </>
        ) : refused ? (
          <>
            <h2>The contract would refuse this file</h2>
            <div class="reason">
              {refused.cell && <b>{refused.cell}</b>}
              <p>{reasonText(refused)}</p>
              <code>{refused.reason}</code>
            </div>
            {others.length > 0 && (
              <>
                <p>{others.length === 1 ? 'One more thing' : `${others.length} more things`} to correct:</p>
                <ul class="cells more-problems">
                  {others.slice(0, 12).map((one, i) => (
                    <li key={i}>
                      {one.cell && <b>{one.cell}</b>} {reasonText(one)}
                    </li>
                  ))}
                </ul>
              </>
            )}
            <p>
              {grid ? 'Change the cell here, or fix it' : 'Fix it'} in your spreadsheet and take the file
              again.
            </p>
          </>
        ) : (
          <>
            <h2>
              {schedule!.payees.length} {schedule!.payees.length === 1 ? 'person' : 'people'},{' '}
              {schedule!.formulas} formulas
            </h2>
            <p>Everything is understood, and every result is right.</p>
            <label class="field">
              Name of the project
              <input
                id="title"
                value={title}
                maxLength={100}
                onInput={(event) => setTitle(event.currentTarget.value)}
              />
            </label>
            {!file.alone && (
              <label class="field">
                Currency
                <select
                  id="currency"
                  value={currency}
                  onChange={(event) => setCurrency(event.currentTarget.value)}
                >
                  <option value="demo">Demonstration dollars, free and worthless</option>
                  <option value="usdc">Circle's test USDC</option>
                </select>
              </label>
            )}
            {!file.alone && (
              <>
                <div class="actions">
                  <button class="main" disabled={!title.trim()} onClick={withWallet}>
                    {wallet ? 'Create it with my wallet' : 'Connect a wallet and create it'}
                  </button>
                </div>
                <p class="hint">
                  You become its owner. {shortName(schedule!.payees[0].name)} and the others then sign on
                  their phone, each with a link of their own.
                </p>
              </>
            )}
            {(file.alone || (currency === 'demo' && !file.draft)) && (
              <>
                <div class="actions">
                  <button
                    class={file.alone ? 'main' : ''}
                    disabled={!title.trim()}
                    onClick={withTestAccounts}
                  >
                    Try it alone, with test accounts
                  </button>
                </div>
                <p class="hint">
                  Replaces the addresses of the sheet with accounts made for the occasion. You sign for
                  everybody.
                </p>
              </>
            )}
          </>
        )}
        {problem && <p class="problem">{problem}</p>}
        {!step && (
          <p>
            {file.draft ? (
              <button
                class="link"
                onClick={() => {
                  setFile(null);
                  void adopt(savedDraft(file.draft!.id) ?? file.draft!);
                }}
              >
                Back to the addresses
              </button>
            ) : (
              <button class="link" onClick={() => setFile(null)}>
                Take another file
              </button>
            )}
          </p>
        )}
      </aside>
    </section>
  );
}
