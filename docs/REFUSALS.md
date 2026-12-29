# Why a file is refused

A refusal has five fields: `reason`, `sheet`, `cell`, `found` and `expected`. The last four are empty when they make no sense. The contract returns it and writes it on the ledger in a `refused` event.

## The file itself

| Reason | Meaning |
|---|---|
| `not_a_workbook` | Not an `.xlsx` file. An old `.xls` or a PDF gets this one |
| `password_protected` | Excel encrypts protected files: nobody could read the signed version |
| `archive_damaged` | An `.xlsx` is a ZIP archive. This one contradicts itself: a size, a checksum or a position is wrong |
| `duplicate_part` | Two parts of the archive, two sheets or two links share a name. Two programs could open two different sheets |
| `macros_inside` | The file contains a program |
| `linked_workbook` | The file reads another file, which nobody signed |
| `xml_damaged` | A part is not written as the format requires, or holds cells that Excel is told to ignore |

## Size

| Reason | Meaning |
|---|---|
| `file_too_large` | The file, one of its parts, its texts, or what the contract must keep of it, is over a limit |
| `too_many_cells` | More than 1,500 cells hold something |
| `too_much_work` | Reading and calculating the file would not fit in one transaction. See [COSTS.md](COSTS.md) |

## What the eye cannot see

| Reason | Meaning |
|---|---|
| `hidden_sheet` | A sheet is hidden |
| `hidden_row` | A row holds something and is hidden, or less than six points high |
| `hidden_column` | A column holds something and is hidden, or less than one character wide |
| `hidden_by_merge` | A cell holds something under a merged one |

## Formulas

| Reason | Meaning |
|---|---|
| `unknown_function` | The function is not in the list of [FORMAT.md](FORMAT.md) |
| `changes_by_itself` | `TODAY`, `RAND` and others: two people opening the same file would see two results |
| `unsupported_formula` | Something in the formula is not supported, or spreadsheets disagree on its result |
| `circular_formula` | A cell depends on itself |
| `bad_names` | A defined name has two meanings, or there are more than 256 of them |
| `number_out_of_range` | A number is too large or too precise to be read exactly |

## Results

| Reason | Meaning |
|---|---|
| `never_calculated` | There is no result to compare with: the file was written by a program and never opened in a spreadsheet. Open it, save it, and try again |
| `value_forged` | The result stored in the file is not what the formula gives. `found` is the stored one, `expected` the real one |

## The schedule

| Reason | Meaning |
|---|---|
| `total_missing` | No cell says `Total received to date` |
| `total_twice` | Two cells say it |
| `total_not_typed` | The cell to its right is not a typed number |
| `table_missing` | No row has the three headers `Payee`, `Due to date`, `Stellar address` |
| `table_twice` | Two rows have them, or one row repeats them |
| `no_payees` | The table is empty |
| `too_many_payees` | More than 40 lines |
| `payee_unnamed` | A line has an address and no name |
| `bad_address` | The address is missing, mistyped, or comes from a formula, which could send the money elsewhere one day. The contract itself cannot be a payee either |
| `due_not_a_number` | For the total in `expected`, a due amount is not a number |
| `due_negative` | For that total, a due amount is negative |
| `pays_too_much` | For that total, the lines add up to more than the money received. One cent per line is forgiven, for rounding |
