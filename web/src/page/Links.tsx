// One link for each person of a schedule, to send to them.

import type { Line } from '../lib/engine';
import { CopyLink, isOnlyHere } from './CopyLink';

interface Props {
  schedule: string;
  payees: Line[];
  /** Those who still have to sign. */
  missing: string[];
}

export function Links({ schedule, payees, missing }: Props) {
  const people = payees.filter(
    ({ address }, i) => payees.findIndex((other) => other.address === address) === i,
  );
  return (
    <section class="links" id="links">
      <div>
        <h2>One link for each person</h2>
        <p>
          On their phone, it says in plain words what they get, lets them sign, and gives them their
          statement.
        </p>
        {isOnlyHere && (
          <p class="hint">This page runs on your computer, so these links only open here for now.</p>
        )}
      </div>
      <ul>
        {people.map(({ name, address }) => (
          <li key={address}>
            <a href={`#/${schedule}/${address}`}>{name}</a>
            {missing.includes(address) && <small>has not signed</small>}
            <CopyLink path={`#/${schedule}/${address}`} who={name}>
              Copy the link
            </CopyLink>
          </li>
        ))}
      </ul>
    </section>
  );
}
