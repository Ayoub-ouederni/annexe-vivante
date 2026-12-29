# Schedule format, version 1

A schedule is an ordinary `.xlsx` workbook. You write it in Excel, LibreOffice or Google Sheets, with your own formulas. The contract looks for two things, and both are visible text on the sheet. There are no hidden names, tags or macros.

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

Upper and lower case do not matter in the texts above, and spaces around them are ignored.

## What the contract checks before accepting a file

1. **The file is sound.** A plain `.xlsx`: no password, no macros, no link to another workbook, no two parts with the same name, no part that unpacks to more than it announces.
2. **Nothing is hidden.** No hidden sheet, row or column that holds a value.
3. **Every formula is understood.** One unknown function anywhere and the file is refused, with the name of the cell. The list is below.
4. **Every stored result is true.** An `.xlsx` file holds each formula and the result your spreadsheet computed. The contract computes everything again and compares. A difference larger than one billionth is refused as `value_forged`.
5. **The split makes sense.** For the total in the file and for several other totals, every due amount is a number, none is negative, and their sum never exceeds the total.

## Functions

`SUM` `SUMIF` `SUMIFS` `SUMPRODUCT` `AVERAGE` `COUNT` `COUNTA` `COUNTIF` `MIN` `MAX` `LARGE` `SMALL` `MEDIAN` `ROUND` `ROUNDUP` `ROUNDDOWN` `INT` `TRUNC` `CEILING` `FLOOR` `ABS` `MOD` `SIGN` `POWER` `IF` `IFS` `IFERROR` `AND` `OR` `NOT` `CHOOSE` `VLOOKUP` `HLOOKUP` `INDEX` `MATCH` `ISBLANK` `ISNUMBER`

Operators: `+ - * / ^ % &`, comparisons, ranges such as `B2:B9`, whole columns such as `B:B`, other sheets, and defined names that point to a cell or a range.

Functions whose result changes by itself, such as `TODAY` or `RAND`, are refused: two people opening the same signed file must see the same numbers.

## Money and rounding

- Amounts are read as the 15 significant digits a spreadsheet shows, then cut down (never up) to the 7 decimals of a Stellar asset.
- What the schedule does not give to anyone stays in the contract and is shown as `unallocated`.
