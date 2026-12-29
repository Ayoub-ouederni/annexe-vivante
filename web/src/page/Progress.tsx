import type { Step } from '../lib/session';

const STEPS: { step: Step; text: string }[] = [
  { step: 'accounts', text: 'Opening an account for each person' },
  { step: 'contract', text: 'Creating the contract, at its own address' },
  { step: 'file', text: 'Sending it the .xlsx file, to be read and calculated' },
];

export function Progress({ step }: { step: Step }) {
  const now = STEPS.findIndex((one) => one.step === step);
  return (
    <ol class="progress" aria-live="polite">
      {STEPS.map(({ step, text }, i) => (
        <li key={step} class={i < now ? 'done' : i === now ? 'now' : ''}>
          {text}
        </li>
      ))}
    </ol>
  );
}
