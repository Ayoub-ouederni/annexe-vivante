// From one's own .xlsx file to a contract.

import { useMemo, useState } from 'preact/hooks';
import { fromHex } from '../lib/bytes';
import { locate, type Position } from '../lib/cells';
import { Rejected, type Signer } from '../lib/network';
import { explainCode, Schedule } from '../lib/schedule';
import { createSession, type Step } from '../lib/session';
import { testDollars } from '../lib/token';
import { reasonText } from '../lib/reasons';
import { barKey, FormulaBar } from './FormulaBar';
import { shortName } from './people';
import { Progress } from './Progress';
import { saveSession } from './sessions';
import { Sheet } from './Sheet';
import { Unreadable } from './Unreadable';
import { loadFile, type World } from './world';

interface Props {
  world: World;
  wallet: Signer | null;
  onWallet: () => Promise<Signer | null>;
}

const EMPTY: Position = { sheet: 0, row: 1, column: 1 };

export function Create({ world, wallet, onWallet }: Props) {
  const { engine, network, deployment } = world;
  const [file, setFile] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [title, setTitle] = useState('');
  const [currency, setCurrency] = useState('demo');
  const [selected, setSelected] = useState<Position>(EMPTY);
  const [step, setStep] = useState<Step | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // A contract whose first file was not sent, because the wallet said no the second time.
  const [unused, setUnused] = useState<{ schedule: Schedule; made: string } | null>(null);
  const reading = useMemo(() => file && engine.read(file.bytes), [engine, file]);
  const { schedule, refused, grid } = reading ?? {};

  const open = (name: string, bytes: Uint8Array) => {
    const read = engine.read(bytes);
    const place = read.refused && read.grid && locate(read.grid, read.refused);
    setFile({ name, bytes });
    setSelected(place || EMPTY);
    setTitle((now) => now || name.replace(/\.xlsx$/i, '').replace(/[-_]+/g, ' '));
    setProblem(null);
  };
  const openTemplate = async (name: string) => open(name, await loadFile(name));

  const work = async (doIt: () => Promise<string>) => {
    setProblem(null);
    setStep('accounts');
    try {
      location.hash = `#/${await doIt()}`;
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

  if (!file || !reading) {
    return (
      <section class="create empty">
        <label
          class="drop"
          onDragOver={(event) => event.preventDefault()}
          onDrop={async (event) => {
            event.preventDefault();
            const dropped = event.dataTransfer?.files[0];
            if (dropped) open(dropped.name, new Uint8Array(await dropped.arrayBuffer()));
          }}
        >
          <b>Drop your .xlsx file here</b>
          <span>or choose it. It is read in this page and sent nowhere.</span>
          <input
            type="file"
            accept=".xlsx"
            onChange={async (event) => {
              const chosen = event.currentTarget.files?.[0];
              if (chosen) open(chosen.name, new Uint8Array(await chosen.arrayBuffer()));
            }}
          />
        </label>
        <div class="needs">
          <h2>What the sheet must have</h2>
          <p>
            A cell <b>Total received to date</b> with a number to its right, and a table with the headers{' '}
            <b>Payee</b>, <b>Due to date</b> and <b>Stellar address</b>. The rest is yours: your rows, your
            formulas, your words.
          </p>
          <p>Or start from a template:</p>
          <div class="actions">
            <button onClick={() => openTemplate('template-film.xlsx')}>Film, investors first</button>
            <button onClick={() => openTemplate('template-label.xlsx')}>
              Record label, several releases
            </button>
          </div>
        </div>
      </section>
    );
  }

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
            <div class="actions">
              <button class="main" disabled={!title.trim()} onClick={withWallet}>
                {wallet ? 'Create it with my wallet' : 'Connect a wallet and create it'}
              </button>
            </div>
            <p class="hint">
              You become its owner. {shortName(schedule!.payees[0].name)} and the others then sign with their
              own wallets, from the link of the schedule.
            </p>
            {currency === 'demo' && (
              <>
                <div class="actions">
                  <button disabled={!title.trim()} onClick={withTestAccounts}>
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
            <button class="link" onClick={() => setFile(null)}>
              Take another file
            </button>
          </p>
        )}
      </aside>
    </section>
  );
}
