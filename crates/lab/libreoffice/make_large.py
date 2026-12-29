# /// script
# requires-python = ">=3.10"
# dependencies = ["openpyxl==3.1.5"]
# ///
"""Large schedules, each one heavy in its own way, calculated by LibreOffice.

They show how far a schedule can go before the contract runs out of instructions.

    uv run crates/lab/libreoffice/make_large.py <folder>
"""

import base64
import hashlib
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from openpyxl import Workbook

SOFFICE = os.environ.get("SOFFICE", "/Applications/LibreOffice.app/Contents/MacOS/soffice")


def address(name):
    """A well-formed account address that nobody owns."""
    body = bytes([6 << 3]) + hashlib.sha256(name.encode()).digest()
    crc = 0
    for byte in body:
        crc ^= byte << 8
        for _ in range(8):
            crc = (crc << 1 ^ 0x1021 if crc & 0x8000 else crc << 1) & 0xFFFF
    return base64.b32encode(body + struct.pack("<H", crc)).decode()


def schedule(total=100_000):
    book = Workbook()
    sheet = book.active
    sheet.title = "Schedule"
    sheet.append(["Total received to date", total])
    sheet.append([])
    return book, sheet


def table(sheet, dues):
    sheet.append(["Payee", "Due to date", "Stellar address"])
    for i, due in enumerate(dues):
        sheet.append([f"Person {i + 1}", due, address(f"person {i}")])


def label(payees=40, sales=400, releases=30):
    """A record label: a list of expenses, one advance to recoup per release."""
    book, sheet = schedule()
    first = 6 + payees
    table(sheet, [f"=ROUND(B{first + 1 + i % releases}*0.4/{payees // releases + 1},2)" for i in range(payees)])
    sheet.append([])
    sheet.append(["Release", "Net of the release", "Advance", "Share"])
    for i in range(releases):
        row = first + i
        sheet.append([f"Release {i + 1}", f"=MAX(0,B$1*D{row}-C{row})", f"=SUMIF(Costs!A$2:A${sales + 1},A{row},Costs!D$2:D${sales + 1})", 1 / releases])
    costs = book.create_sheet("Costs")
    costs.append(["Release", "Month", "Nature", "Amount"])
    for i in range(sales):
        costs.append([f"Release {i * 7 % releases + 1}", f"2026-{i % 12 + 1:02}", ["Mastering", "Pressing", "Press", "Video"][i % 4], round(10 + i * 37 % 91 + i / 8, 2)])
    return book


def chain(length=1500):
    """Each cell depends on the one above, down from the total."""
    book, sheet = schedule()
    table(sheet, [f"=E{length}/2", f"=E{length}/4"])
    sheet["E1"] = "=B1*0.5"
    for row in range(2, length + 1):
        sheet[f"E{row}"] = f"=MIN(E{row - 1},B$1)"
    return book


def tiers(rows=600):
    """A long table of tiers, all of them read for each person at every total."""
    book, sheet = schedule()
    table(sheet, [f"=MIN(B$1,SUMIF(F$1:F${rows},\"<\"&B$1,G$1:G${rows}))/{20 + i}" for i in range(8)])
    for row in range(1, rows + 1):
        sheet[f"F{row}"] = row * 150
        sheet[f"G{row}"] = 100
    return book


def texts(rows=2000, length=70):
    """Contract clauses in full, next to a small calculation."""
    book, sheet = schedule()
    table(sheet, ["=B1*0.5", "=B1*0.5"])
    for row in range(1, rows + 1):
        words = hashlib.sha256(str(row).encode()).hexdigest() * 2
        sheet[f"H{row}"] = f"Clause {row}: {words}"[:length]
    return book


def main():
    target = Path(sys.argv[1])
    target.mkdir(parents=True, exist_ok=True)
    books = {"label": label(), "chain": chain(), "tiers": tiers(), "texts": texts()}
    with tempfile.TemporaryDirectory() as folder:
        for name, book in books.items():
            book.save(f"{folder}/{name}.xlsx")
        files = [f"{folder}/{name}.xlsx" for name in books]
        profile = f"-env:UserInstallation=file://{folder}/profile"
        subprocess.run([SOFFICE, profile, "--headless", "--convert-to", "xlsx:Calc MS Excel 2007 XML", "--outdir", str(target), *files], check=True, capture_output=True)


if __name__ == "__main__":
    main()
