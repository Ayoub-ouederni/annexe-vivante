// The bottom of the page, where people sign.

import type { Line } from '../lib/engine';
import { handOf, listNames, shortName, signatureOf } from './people';

interface Props {
  payees: Line[];
  wanted?: string[];
  signed?: string[];
  hidden: boolean;
  nameOf: (address: string) => string;
  /** How to sign for someone, when the visitor can. */
  onSign: (address: string) => (() => void) | undefined;
}

export function Signatures({ payees, wanted, signed = [], hidden, nameOf, onSign }: Props) {
  if (hidden) return null;
  // Before anything is sent, five empty lines.
  const everyone = [...new Set(payees.map(({ address }) => address))];
  const people = wanted ?? everyone;
  const untouched = everyone.filter((address) => !people.includes(address));
  const lineOf = (address: string) => {
    const line = payees.findIndex((payee) => payee.address === address);
    return line < 0 ? people.indexOf(address) : line;
  };
  return (
    <ul class="signatures" aria-label="Signatures">
      {people.map((address) => {
        const done = signed.includes(address);
        const sign = done ? undefined : onSign(address);
        return (
          <li key={address} class={done ? 'done' : ''}>
            {done && (
              <span class="ink" style={handOf(lineOf(address))} aria-hidden="true">
                {signatureOf(nameOf(address))}
              </span>
            )}
            {sign && <button onClick={sign}>Sign</button>}
            <span class="who">
              {nameOf(address)}
              <span class="sr">{done ? ' has signed' : ' has not signed'}</span>
            </span>
          </li>
        );
      })}
      {untouched.length > 0 && (
        <li class="untouched">
          Nothing changes for {listNames(untouched.map((one) => shortName(nameOf(one))))}
        </li>
      )}
    </ul>
  );
}
