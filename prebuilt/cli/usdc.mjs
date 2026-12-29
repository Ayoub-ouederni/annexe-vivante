import { D as ONE, O as formatAmount, _ as Network, a as link, c as read, f as title, g as EXPLORER, i as green, n as dollars, o as loadDeployment, r as expect, s as loadEngine, t as bold, u as say, w as sha256 } from "./lib-terminal.mjs";
import { i as openSession, n as createSession, o as Token, r as filmPlot, s as testDollars, t as FILM } from "./lib-session.mjs";
// scripts/usdc.ts
var network = new Network();
var engine = await loadEngine();
var deployment = await loadDeployment();
title("A small film paid in Circle's test USDC");
var film = engine.edit(await read("templates/film.xlsx"), [{
	sheet: 0,
	row: 8,
	column: 2,
	text: "14.40"
}]);
var saved = await createSession({
	network,
	engine,
	deployment,
	currency: testDollars
}, {
	...filmPlot(film),
	title: "A Shorter Shore"
});
var { schedule, people, buyer, keeper, file, transactions } = openSession(network, saved);
transactions.forEach((one) => {
	say(one.what);
	link(one.hash);
});
var others = people.filter((person) => person !== keeper);
var signed = await schedule.sign(others, await sha256(file), keeper);
expect("verdict", signed.value.kind, "active");
say("Signed by everyone");
link(signed.hash);
title("18.40 USDC arrive");
link((await new Token(network, testDollars.address).transfer(buyer, schedule.address, 184n * ONE / 10n)).hash);
var shared = await schedule.distribute(buyer);
say("Shared");
link(shared.hash);
var { payees, available } = await schedule.status();
shared.value.forEach(({ amount, delivered }, i) => say(`${payees[i].name.padEnd(26)}${formatAmount(amount).padStart(8)}${delivered ? "" : "  held"}`));
expect("shares", shared.value.map(({ amount }) => dollars(amount)), [
	1.84,
	14.4,
	.86,
	.87,
	.43
]);
expect("left", available, 0n);
title("The composer claims");
var claimed = await schedule.claim(people[FILM.composer]);
expect("claimed", dollars(claimed.value), .43);
link(claimed.hash);
say(green(`Everyone is paid. ${bold(`${EXPLORER}/contract/${schedule.address}`)}`));
export {};
