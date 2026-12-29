# /// script
# requires-python = ">=3.11"
# dependencies = ["openpyxl==3.1.5"]
# ///
"""Writes workbooks full of random formulas and lets LibreOffice calculate them.

    uv run crates/lab/libreoffice/make_sheets.py <folder> <workbooks> [seed]

The results LibreOffice stores in the files are the reference the engine is compared with:
`lab workbooks <folder>/*.xlsx`. The files kept in crates/engine/tests/libreoffice are the
first 40 of seed 7 that the engine accepts whole; `lab strict` tells which.

There is no `TRUE` or `FALSE` in the data: Excel and LibreOffice add them up differently, and
the engine refuses to choose.
"""

import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from openpyxl import Workbook

ROWS = 14  # rows of typed data, in columns A to E
FORMULA_COLUMNS = "GHI"
FORMULA_ROWS = 22
WORDS = ["Music", "Film", "music", "Rent", "Travel", "yes", "no", "Sales"]


def soffice() -> str:
    found = shutil.which("soffice") or "/Applications/LibreOffice.app/Contents/MacOS/soffice"
    if not Path(found).exists():
        sys.exit("LibreOffice is needed to calculate the sheets")
    return found


class Sheet:
    """Random typed data, then formulas that read the data and the formulas above them."""

    def __init__(self, dice: random.Random):
        self.dice = dice
        self.done: list[str] = []

    def amount(self) -> float | int:
        d = self.dice
        return d.choice(
            [
                d.randint(0, 20),
                d.randint(100, 2_000_000),
                round(d.uniform(0, 100_000), 2),
                round(d.uniform(-5_000, 5_000), 2),
                d.choice([0.1, 0.4, 0.025, 1 / 3, 0.15, 2.5]),
            ]
        )

    def fill(self, sheet) -> None:
        d = self.dice
        ladder = sorted(d.sample(range(1, 400), ROWS))
        for row in range(1, ROWS + 1):
            sheet[f"A{row}"] = self.amount()
            sheet[f"B{row}"] = d.choice([self.amount(), self.amount(), self.amount(), None, d.choice(WORDS)])
            sheet[f"C{row}"] = d.choice(WORDS)
            sheet[f"D{row}"] = d.choice([0.05, 0.1, 0.2, 0.25, 0.4, 1, 2])
            sheet[f"E{row}"] = ladder[row - 1]
        for row in range(1, FORMULA_ROWS + 1):
            for column in FORMULA_COLUMNS:
                sheet[f"{column}{row}"] = "=" + self.number(0)
                self.done.append(f"{column}{row}")

    def cell(self) -> str:
        d = self.dice
        if self.done and d.random() < 0.35:
            return d.choice(self.done)
        name = f"{d.choice('AAABDE')}{d.randint(1, ROWS)}"
        return d.choice([name, name, name, "$" + name, name[0] + "$" + name[1:]])

    def area(self, columns: str = "ABDE") -> str:
        d = self.dice
        first, last = sorted((d.randint(1, ROWS), d.randint(1, ROWS)))
        column = d.choice(columns)
        other = max(column, d.choice(columns)) if d.random() < 0.3 else column
        return f"{column}{first}:{other}{last}"

    def constant(self) -> str:
        return self.dice.choice(["0", "1", "2", "3", "100", "0.5", "10%", "1.5E3", "0.1", "12.34", "1000"])

    def whole(self) -> str:
        return str(self.dice.randint(1, 3))

    def text(self) -> str:
        d = self.dice
        return d.choice([f'"{d.choice(WORDS)}"', f"C{d.randint(1, ROWS)}"])

    def condition(self, depth: int) -> str:
        d = self.dice
        a, b = self.number(depth + 1), self.number(depth + 1)
        kind = d.random()
        if kind < 0.6:
            return f"{a}{d.choice(['<', '<=', '>', '>=', '=', '<>'])}{b}"
        if kind < 0.7:
            return f"{self.text()}={self.text()}"
        if kind < 0.8:
            return f"AND({a}>{b},{self.cell()}<100)"
        if kind < 0.9:
            return f"OR({a}<{b},{self.cell()}>100)"
        return f"NOT({a}>{b})"

    def criterion(self) -> str:
        d = self.dice
        return d.choice([f'">{d.randint(0, 200)}"', f'"<={d.randint(0, 200)}"', f"D{d.randint(1, ROWS)}", f'"<>{d.randint(0, 3)}"'])

    def number(self, depth: int) -> str:
        d = self.dice
        if depth > 2 or d.random() < 0.3 * depth:
            return d.choice([self.cell(), self.cell(), self.constant()])
        n = lambda: self.number(depth + 1)
        first, last = sorted((d.randint(1, ROWS), d.randint(1, ROWS)))
        makers = [
            lambda: f"{n()}+{n()}",
            lambda: f"({n()}-{n()})",
            lambda: f"{n()}*{n()}",
            lambda: f"{n()}/{n()}",
            lambda: f"({n()}+{n()})*{self.cell()}",
            lambda: f"-{self.cell()}",
            lambda: f"{self.cell()}*{d.randint(1, 60)}%",
            lambda: f"{self.cell()}^{self.whole()}",
            lambda: f"SUM({self.area()})",
            lambda: f"SUM({self.area()},{n()})",
            lambda: f"MIN({n()},{n()})",
            lambda: f"MAX(0,{n()})",
            lambda: f"MAX({self.area()})",
            lambda: f"MIN({self.area()})",
            lambda: f"AVERAGE({self.area()})",
            lambda: f"COUNT({self.area()})",
            lambda: f"COUNTA({self.area('ABC')})",
            lambda: f"MEDIAN({self.area()})",
            lambda: f"LARGE({self.area()},{d.randint(1, 4)})",
            lambda: f"SMALL({self.area()},{d.randint(1, 4)})",
            lambda: f"ROUND({n()},{d.randint(-2, 4)})",
            lambda: f"ROUNDUP({n()},{d.randint(-2, 4)})",
            lambda: f"ROUNDDOWN({n()},{d.randint(-2, 4)})",
            lambda: f"INT({n()})",
            lambda: f"TRUNC({n()})",
            lambda: f"TRUNC({n()},{d.randint(0, 3)})",
            lambda: f"ABS({n()})",
            lambda: f"SIGN({n()})",
            lambda: f"MOD({n()},{d.choice(['3', '7', '0.5', self.cell()])})",
            lambda: f"POWER({self.cell()},{self.whole()})",
            lambda: f"CEILING(ABS({n()}),{d.choice(['1', '5', '0.5', '100'])})",
            lambda: f"FLOOR(ABS({n()}),{d.choice(['1', '5', '0.5', '100'])})",
            lambda: f"IF({self.condition(depth)},{n()},{n()})",
            lambda: f"IF({self.condition(depth)},{n()},{n()})",
            lambda: f"IFERROR({n()}/{self.cell()},{n()})",
            lambda: f"CHOOSE({d.randint(1, 3)},{n()},{n()},{n()})",
            lambda: f"VLOOKUP({d.randint(1, 450)},E1:F{ROWS},1)",
            lambda: f"VLOOKUP(E{d.randint(1, ROWS)},E{first}:E{last},1,FALSE)",
            lambda: f"INDEX(A1:E{ROWS},{d.randint(1, ROWS)},{d.choice([1, 4, 5])})",
            lambda: f"INDEX(A1:A{ROWS},MATCH({self.text()},C1:C{ROWS},0))",
            lambda: f"MATCH({d.randint(1, 450)},E1:E{ROWS})",
            lambda: f"SUMIF(C1:C{ROWS},{self.text()},A1:A{ROWS})",
            lambda: f"SUMIF(E1:E{ROWS},{self.criterion()})",
            lambda: f"SUMIFS(A1:A{ROWS},C1:C{ROWS},{self.text()},E1:E{ROWS},{self.criterion()})",
            lambda: f"COUNTIF(E{first}:E{last},{self.criterion()})",
            lambda: f"SUMPRODUCT(A{first}:A{last},D{first}:D{last})",
            lambda: f"IF(ISNUMBER({self.cell()}),{n()},0)",
            lambda: f"IF(ISBLANK(B{d.randint(1, ROWS)}),1,{n()})",
            lambda: f"IF(ISERROR({n()}),1,{n()})",
        ]
        return d.choice(makers)()


def main() -> None:
    folder, count = Path(sys.argv[1]), int(sys.argv[2])
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as raw:
        for i in range(count):
            dice = random.Random(f"{seed}-{i}")
            book = Workbook()
            Sheet(dice).fill(book.active)
            for title in ("Second", "Third"):
                Sheet(dice).fill(book.create_sheet(title))
            book.save(Path(raw) / f"random-{seed}-{i:03}.xlsx")
        files = sorted(str(path) for path in Path(raw).glob("*.xlsx"))
        with tempfile.TemporaryDirectory() as profile:
            subprocess.run(
                [soffice(), f"-env:UserInstallation=file://{profile}", "--headless", "--convert-to",
                 "xlsx:Calc MS Excel 2007 XML", "--outdir", str(folder), *files],
                check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
    print(f"{len(files)} workbooks in {folder}")


main()
