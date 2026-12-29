// The same contract with Circle's own test dollars, for 18.40: nothing in it depends on the
// asset of the demonstration.

import { formatAmount, ONE } from '../web/src/lib/amounts';
import { sha256 } from '../web/src/lib/bytes';
import { EXPLORER, Network } from '../web/src/lib/network';
import { createSession, FILM, filmPlot, openSession } from '../web/src/lib/session';
import { testDollars, Token } from '../web/src/lib/token';
import { bold, dollars, expect, green, link, loadDeployment, loadEngine, read, say, title } from './terminal';

const network = new Network();
const engine = await loadEngine();
const deployment = await loadDeployment();

title("A small film paid in Circle's test USDC");
// The investors put 14.40 in this one, not 14,400.
const film = engine.edit(await read('templates/film.xlsx'), [{ sheet: 0, row: 8, column: 2, text: '14.40' }]);
const saved = await createSession(
  { network, engine, deployment, currency: testDollars },
  { ...filmPlot(film!), title: 'A Shorter Shore' },
);
const { schedule, people, buyer, keeper, file, transactions } = openSession(network, saved);
transactions.forEach((one) => {
  say(one.what);
  link(one.hash);
});
const others = people.filter((person) => person !== keeper);
const signed = await schedule.sign(others, await sha256(file), keeper);
expect('verdict', signed.value.kind, 'active');
say('Signed by everyone');
link(signed.hash);

title('18.40 USDC arrive');
link(
  (await new Token(network, testDollars.address).transfer(buyer, schedule.address, (184n * ONE) / 10n)).hash,
);
const shared = await schedule.distribute(buyer);
say('Shared');
link(shared.hash);
const { payees, available } = await schedule.status();
shared.value.forEach(({ amount, delivered }, i) =>
  say(`${payees[i].name.padEnd(26)}${formatAmount(amount).padStart(8)}${delivered ? '' : '  held'}`),
);
expect(
  'shares',
  shared.value.map(({ amount }) => dollars(amount)),
  [1.84, 14.4, 0.86, 0.87, 0.43],
);
expect('left', available, 0n);

title('The composer claims');
const claimed = await schedule.claim(people[FILM.composer]);
expect('claimed', dollars(claimed.value), 0.43);
link(claimed.hash);
say(green(`Everyone is paid. ${bold(`${EXPLORER}/contract/${schedule.address}`)}`));
