# Schedule format, version 1

A schedule is an ordinary `.xlsx` workbook. You write it in your spreadsheet program, with your own formulas. The contract looks for two things, and both are visible text on the sheet. There are no hidden names, tags or macros.

The schedules of this repository were saved by LibreOffice. Hundreds of real workbooks saved by Microsoft Excel, and a few by Google Sheets, are read too, but nobody has written a schedule with them yet.

## 1. The total cell

One cell must contain the text `Total received to date`. The cell directly to its right holds a **typed number**, not a formula.

- In your spreadsheet you can type any amount there to see who gets what.
- In the contract, this cell is replaced by the real total: every unit of money the contract has received since the beginning. It is not the amount of the last payment.

This is why the schedule is cumulative. Each line says what a person must have received *in total* for a given total income. The contract pays the difference with what they already got.

## 2. The payee table

One row must contain these three headers, in any column order, next to any other columns you like:

| Header | What the rows below must contain |
|---|---|
| `Payee` | A name, for people to read |
| `Due to date` | The total due to this person since the beginning, usually a formula |
| `Stellar address` | An account (`G...`) or a contract (`C...`) |

The table ends at the first row where both the payee and the address are empty. The same address may appear on several rows: the contract adds them up.

Only letters and digits count in the texts above: capitals, spaces and punctuation do not matter.

## 3. From an old file

The page ("Your own file") and [the command](../skills/live-schedule/SKILL.md) add these two things to a copy of an existing workbook. The rules are few, and everything that changes is listed:

- A new first sheet, `Live Schedule`, holds the total cell and the table. The amounts point to the cells of the old sheet.
- The cell where the owner used to type the income now reads the total, plus what came in before the contract.
- `Before the contract` is what each person already got. It is taken away from their amount, never below zero.
- What the contract refuses is made plain: a formula it does not know, or one that changes by itself, becomes the number it gave. Hidden sheets, rows and columns show. Sheets that no payment depends on are left out, and so are programs, links to other files, pictures and comments.
- If the file is still too large, only the cells that decide the payments are kept, with the words next to them.

## What the contract checks before accepting a file

1. **The file is sound.** A plain `.xlsx`: no password, no macros, no link to another workbook, no two parts with the same name, no part that unpacks to more than it announces.
2. **Nothing is hidden.** No hidden sheet, and no value in a hidden row or column, in a row less than six points high, in a column less than one character wide, or under a merged cell.
3. **Every formula is understood.** One unknown function anywhere and the file is refused, with the name of the cell. The list is below.
4. **Every stored result is true.** An `.xlsx` file holds each formula and the result your spreadsheet computed. The contract computes everything again and compares. Spreadsheets differ in the last digits: a gap under one billionth, or beyond the twelfth digit of a large number, is forgiven. Anything else is refused as `value_forged`.
5. **The split makes sense.** For the total in the file, for the money already received, and for up to 13 other totals, every due amount is a number, none is negative, and together they do not exceed the total. One cent per line is forgiven, for rounding: the contract never pays more than it has received. The other totals are round numbers from 1 to 100 million and the amounts written in the sheet, because that is where the rules change. A line can still break for a total that was not tried: then [this line waits](INTERFACE.md#rules-for-money), and the others are paid.
6. **It fits.** The contract does all this in one transaction, which limits the size of a sheet. See [COSTS.md](COSTS.md).

Every rule has a name, and a refusal gives the name and the cell: see [REFUSALS.md](REFUSALS.md).

## Functions

`SUM` `SUMIF` `SUMIFS` `SUMPRODUCT` `AVERAGE` `COUNT` `COUNTA` `COUNTIF` `MIN` `MAX` `LARGE` `SMALL` `MEDIAN` `ROUND` `ROUNDUP` `ROUNDDOWN` `INT` `TRUNC` `CEILING` `FLOOR` `ABS` `MOD` `SIGN` `POWER` `IF` `IFS` `IFERROR` `AND` `OR` `NOT` `CHOOSE` `VLOOKUP` `HLOOKUP` `INDEX` `MATCH` `ISBLANK` `ISNUMBER` `ISERROR` `TRUE` `FALSE`

Operators: `+ - * / ^ % &`, comparisons, ranges such as `B2:B9`, whole columns such as `B:B`, other sheets, and defined names that point to a cell or a range.

Functions whose result changes by itself, such as `TODAY` or `RAND`, are refused: two people opening the same signed file must see the same numbers.

Excel, LibreOffice and Google Sheets do not always agree. Where they give different results, the engine refuses instead of choosing: for example a `SUM` over cells that hold `TRUE`, or a comparison between a number and `TRUE`.

## Money and rounding

- Amounts are read as the 15 significant digits a spreadsheet shows, then cut down to the 7 decimals of a Stellar asset. The eighth decimal is rounded first, so that a rest of 0.43 that a computer stores as 0.429999999999999 is paid as 0.43.
- What the schedule does not give to anyone stays in the contract and is shown as `available`.
