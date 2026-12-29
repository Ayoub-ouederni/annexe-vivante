# /// script
# requires-python = ">=3.10"
# dependencies = ["openpyxl==3.1.5"]
# ///
"""Lays out the schedule workbooks, then lets LibreOffice calculate and save them.

openpyxl writes the formulas without results. LibreOffice opens each file, computes
every formula and saves it again, so the published .xlsx files come out of a real
spreadsheet, results included.

    uv run templates/build/make_templates.py            # the published files
    uv run templates/build/make_templates.py --out DIR  # somewhere else
"""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

from openpyxl import Workbook
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side

HERE = Path(__file__).resolve().parent
SOFFICE = os.environ.get("SOFFICE", "/Applications/LibreOffice.app/Contents/MacOS/soffice")

INK, SOFT, LINE = "1B2A2F", "6B7A80", "C9D2D4"
INPUT, HEAD, MONEY = "FFF4CC", "1F4E4A", "EAF3F0"


class Sheet:
    """A thin layer over openpyxl that keeps the workbooks looking alike."""

    def __init__(self, title: str, widths: dict[str, int]):
        self.book = Workbook()
        self.ws = self.book.active
        self.ws.title = title
        self.ws.sheet_view.showGridLines = False
        for column, width in widths.items():
            self.ws.column_dimensions[column].width = width

    def put(self, cell, value, *, bold=False, color=INK, size=11, fill=None, fmt=None, italic=False, right=False):
        c = self.ws[cell]
        c.value = value
        c.font = Font(name="Arial", bold=bold, color=color, size=size, italic=italic)
        c.alignment = Alignment(horizontal="right" if right else None, vertical="center")
        if fill:
            c.fill = PatternFill("solid", fgColor=fill)
        if fmt:
            c.number_format = fmt
        return c

    def title(self, text, note):
        self.put("A1", text, bold=True, size=16)
        self.put("A2", note, color=SOFT, italic=True)
        self.ws.row_dimensions[1].height = 26

    def term(self, row, label, value, fmt, note=""):
        self.put(f"A{row}", label)
        self.put(f"B{row}", value, fill=INPUT, fmt=fmt)
        if note:
            self.put(f"C{row}", note, color=SOFT, italic=True)

    def header(self, row, names):
        for column, name in zip("ABCDE", names):
            self.put(f"{column}{row}", name, bold=True, color="FFFFFF", fill=HEAD, right=name == "Due to date")

    def line(self, row, name, rule, formula, address):
        thin = Border(bottom=Side(style="thin", color=LINE))
        self.put(f"A{row}", name)
        self.put(f"B{row}", rule, color=SOFT)
        self.put(f"C{row}", formula, fill=MONEY, fmt="#,##0.00", bold=True)
        self.put(f"D{row}", address, size=9, color=SOFT)
        for column in "ABCD":
            self.ws[f"{column}{row}"].border = thin


def film(people, share=0.40):
    """The demonstration schedule: five payees, one cell to argue about (B9)."""
    s = Sheet("Recoupment schedule", {"A": 34, "B": 34, "C": 18, "D": 66})
    s.title("The Long Shore: recoupment schedule", "Demonstration file. The film and the people are invented.")
    s.put("A4", "Total received to date", bold=True)
    s.put("B4", 18400, bold=True, fill=INPUT, fmt="#,##0.00")
    s.put("C4", "Everything the film has earned since the beginning", color=SOFT, italic=True)
    s.put("A6", "Terms", bold=True)
    s.term(7, "Distributor commission", 0.10, "0%")
    s.term(8, "Investment to pay back", 14400, "#,##0.00")
    s.term(9, "Producer share of net profit", share, "0%")
    s.header(11, ["Payee", "Rule", "Due to date", "Stellar address"])
    s.line(12, "Northlight Distribution", "1st: commission on everything", "=ROUND(B4*B7,2)", people["distributor"])
    s.line(13, "Investors", "2nd: until their money is back", "=MIN(B4-C12,B8)", people["investors"])
    s.line(14, "Maya Lind, producer", "3rd: share of net profit", "=ROUND(B20*B9,2)", people["producer"])
    s.line(15, "Tom Okafor, director", "3rd: two thirds of what remains", "=ROUND((B20-C14)*2/3,2)", people["director"])
    s.line(16, "Ines Duarte, composer", "3rd: the rest", "=B20-C14-C15", people["composer"])
    s.put("A18", "Check", bold=True)
    s.put("A19", "Sum of all payees")
    s.put("B19", "=SUM(C12:C16)", fmt="#,##0.00")
    s.put("A20", "Net profit")
    s.put("B20", "=MAX(0,B4-C12-C13)", fmt="#,##0.00")
    s.put("A21", "Left over")
    s.put("B21", "=B4-B19", fmt="#,##0.00")
    return s.book


def film_full(people):
    """A longer film schedule, in the order of payment used by public film funds."""
    s = Sheet("Recoupment schedule", {"A": 38, "B": 40, "C": 18, "D": 66})
    s.title("Film recoupment schedule", "Template. Replace the yellow cells, the names and the addresses.")
    s.put("A4", "Total received to date", bold=True)
    s.put("B4", 250000, bold=True, fill=INPUT, fmt="#,##0.00")
    s.put("A6", "Terms", bold=True)
    s.term(7, "Collection fee", 0.01, "0.0%")
    s.term(8, "Sales commission", 0.15, "0.0%")
    s.term(9, "Sales expenses, at most", 20000, "#,##0.00")
    s.term(10, "Public fund investment", 90000, "#,##0.00")
    s.term(11, "Private investment", 60000, "#,##0.00")
    s.term(12, "Premium for investors", 0.10, "0.0%")
    s.term(13, "Investors' share of net profit", 0.50, "0.0%")
    s.header(15, ["Payee", "Rule", "Due to date", "Stellar address"])
    s.line(16, "Collection agent", "1st: fee on everything", "=ROUND(B4*B7,2)", people["distributor"])
    s.line(17, "Sales agent", "2nd: commission, then expenses", "=ROUND(B4*B8,2)+MIN(B4-C16-ROUND(B4*B8,2),B9)", people["producer"])
    s.line(18, "Public film fund", "3rd: equal footing with premium, then profit",
           "=ROUND(MIN(B25,B26)*B10/(B10+B11),2)+ROUND(B27*B13*B10/(B10+B11),2)", people["investors"])
    s.line(19, "Private investor", "3rd: equal footing with premium, then profit",
           "=ROUND(MIN(B25,B26)*B11/(B10+B11),2)+ROUND(B27*B13*B11/(B10+B11),2)", people["director"])
    s.line(20, "Production company", "4th: the rest of net profit", "=B4-SUM(C16:C19)", people["composer"])
    s.put("A22", "Check", bold=True)
    s.put("A23", "Sum of all payees")
    s.put("B23", "=SUM(C16:C20)", fmt="#,##0.00")
    s.put("A25", "Available after the sales agent")
    s.put("B25", "=B4-C16-C17", fmt="#,##0.00")
    s.put("A26", "Investments with premium")
    s.put("B26", "=(B10+B11)*(1+B12)", fmt="#,##0.00")
    s.put("A27", "Net profit")
    s.put("B27", "=MAX(0,B25-B26)", fmt="#,##0.00")
    return s.book


def label(people):
    """A record: costs first, then a royalty rate that rises with income (VLOOKUP)."""
    s = Sheet("Royalties", {"A": 34, "B": 40, "C": 18, "D": 66})
    s.title("Record label royalty split", "Template. Replace the yellow cells, the names and the addresses.")
    s.put("A4", "Total received to date", bold=True)
    s.put("B4", 32000, bold=True, fill=INPUT, fmt="#,##0.00")
    s.put("A6", "Terms", bold=True)
    s.term(7, "Recording costs to pay back", 7500, "#,##0.00")
    s.term(8, "Producer points", 0.03, "0%")
    s.put("A10", "Income after costs, from", bold=True)
    s.put("B10", "Artist share", bold=True)
    for row, (start, rate) in enumerate([(0, 0.50), (10000, 0.55), (50000, 0.60)], start=11):
        s.put(f"A{row}", start, fill=INPUT, fmt="#,##0.00")
        s.put(f"B{row}", rate, fill=INPUT, fmt="0%")
    s.header(15, ["Payee", "Rule", "Due to date", "Stellar address"])
    s.line(16, "Studio", "1st: recording costs", "=MIN(B4,B7)", people["distributor"])
    s.line(17, "Artist", "2nd: rate from the table, band by band",
           "=ROUND(MIN(B21,A12)*B11+MAX(0,MIN(B21,A13)-A12)*B12+MAX(0,B21-A13)*B13,2)", people["investors"])
    s.line(18, "Record producer", "2nd: points on income after costs", "=ROUND(B21*B8,2)", people["producer"])
    s.line(19, "Label", "3rd: the rest", "=B4-SUM(C16:C18)", people["director"])
    s.put("A21", "Income after costs")
    s.put("B21", "=MAX(0,B4-B7)", fmt="#,##0.00")
    s.put("A22", "Artist rate on the next sale")
    s.put("B22", "=VLOOKUP(B21,A11:B13,2,TRUE)", fmt="0%")
    return s.book


def recalculate(sources: list[Path], out: Path):
    """Opens the files in LibreOffice, computes them and saves them as .xlsx."""
    with tempfile.TemporaryDirectory() as profile:
        subprocess.run(
            [SOFFICE, f"-env:UserInstallation=file://{profile}", "--headless", "--calc",
             "--convert-to", "xlsx:Calc MS Excel 2007 XML", "--outdir", str(out), *map(str, sources)],
            check=True, stdout=subprocess.DEVNULL, timeout=300,
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=HERE.parent)
    out = parser.parse_args().out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    people = json.loads((HERE / "people.json").read_text())
    books = {
        "film": film(people),
        "film-45-percent": film(people, share=0.45),
        "template-film": film_full(people),
        "template-label": label(people),
    }
    with tempfile.TemporaryDirectory() as tmp:
        sources = []
        for name, book in books.items():
            path = Path(tmp) / f"{name}.xlsx"
            book.save(path)
            sources.append(path)
        recalculate(sources, out)
    for name in books:
        print(out / f"{name}.xlsx")


if __name__ == "__main__":
    main()
