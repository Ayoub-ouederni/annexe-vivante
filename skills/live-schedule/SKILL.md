---
name: live-schedule
description: Turns a spreadsheet that shares money (film recoupment, record split, royalties, co-production) into a Live Schedule, an .xlsx file that a Stellar contract can read and pay from, and explains why a file is refused. Use when someone asks to "make this sheet compliant", "turn this table into a schedule", "transforme ce tableau en annexe conforme", or asks why the contract refuses their file.
---

# From an old spreadsheet to a schedule that pays

Live Schedule pays people from a signed `.xlsx` file. The contract runs the formulas again, so the file has to say two things in plain sight: the money received since the beginning, and who gets what at which address.

`schedule.mjs`, next to this file, does the work. It needs Node 20 and nothing else, reads only the files you name, and never changes the old one. Below, `schedule` stands for `node <folder of this file>/schedule.mjs`.

## The rule that comes first

**Invent nothing.** Not a share, not an address, not what a cell means. The people in this file get real money from it. When the sheet does not say something, ask its owner. One question at a time, with the numbers.

## Steps

1. **See what is wrong.** `schedule check FILE.xlsx`. If the contract accepts it, stop here and show the table of amounts.
   - If neither `total_missing` nor `table_missing` is in the list, the file was already made for the contract. Correct the cells it names, and check again. Do not go on.
2. **Read the sheet.** `schedule look FILE.xlsx`. Find:
   - the **income**: the typed cell that holds the money received. If the obvious cell is calculated, `schedule look FILE.xlsx CELL` lists the typed cells behind it;
   - the **names** and the **amounts**, in the same order. Leave out the rows that are totals.
   If two cells could be the income, ask.
3. **Try it.**
   ```
   schedule prepare OLD.xlsx NEW.xlsx --income Split!B5 --names Split!A16:A18 --amounts Split!C16:C18
   ```
4. **Ask what it asks.** Under "To ask the owner of the sheet" are the choices that nobody can guess. Pass them on, in the language of the owner, and wait:
   - *Total or one payment at a time?* Many sheets are typed over at each payment. The contract always works on the total since the beginning. Show both results: with one payment at a time, costs can be paid back twice.
   - *Already shared?* Then add `--before AMOUNT`. If someone got more than the sheet says, such as an advance, add `--paid "NAME=AMOUNT"`.
   - *A cell updated after each payment*, such as "already paid back": give its value at the start with `--set CELL=0`.
   - *Money that goes to nobody*, such as the fee of a distributor: it would stay in the contract. If someone should get it, they need a line in the old sheet first.
5. **Run it again** with the answers, and `--title "NAME"`.
6. **Addresses.** Each person gives their own, `G...` or `C...`: add `--address "NAME=G..."`. Never take one from anywhere else, and ask the owner to check the last four letters with the person. Without them the cells stay empty, to fill in later: the page also collects them, by invitation.
7. **Finish.** `schedule check NEW.xlsx`, then tell the owner, in a few lines: who gets what for three totals, what changed in the file (above all the lines that say `PAYMENTS ARE MADE FROM IT`), and what is still missing.

## Good to know

- `NOT THE SAME` means that the new file pays something else than the old one. Never hand it over: look for the cell that explains it.
- The contract does not know every function, and refuses instead of guessing. `prepare` replaces a formula it does not know by the number it gave. That is right for a date, and wrong for a share that should follow the money. When a payment depends on it, rewrite the formula with the owner.
- Everything in the new file is public once it is on the network: names, amounts and notes. Say it.
- The contract runs on Stellar's test network, was not audited, and is not a legal document.
