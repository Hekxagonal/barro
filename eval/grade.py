#!/usr/bin/env python3
"""Blind grading of evaluation rounds, by a person.

    python eval/grade.py sheet --out eval-runs/grades-1 eval-runs/detail eval-runs/phase3-widen
    python eval/grade.py score eval-runs/grades-1

`sheet` draws the same request of every round side by side, under the letters
A, B, ... in an order that changes from row to row, and writes `grades.md`: the
rubric followed by one empty table per request. Fill in shape and finish from 1
to 5, then `score` opens the key and gives the mean of each round. Do not open
`key.json` before grading. Folders with a `grades.csv`, from before, still score.

It reads rounds already run and starts no model session. Needs Pillow.
"""

import argparse
import csv
import json
import pathlib
import random
import sys

ROWS_PER_SHEET = 5
MARKS = ("shape", "finish")
RUBRIC = pathlib.Path(__file__).resolve().parent / "rubric.md"


def sheet(args) -> None:
    from PIL import Image, ImageDraw, ImageFont

    rounds = [r.resolve() for r in args.rounds]
    if len(set(rounds)) < 2:
        sys.exit("error: give two or more different rounds to compare")
    if any((args.out / name).exists() for name in ("grades.md", "grades.csv")):
        sys.exit(f"error: {args.out} already holds grades; use another folder")
    pictures = [{p.parent.name for p in r.glob("*/view.png")} for r in rounds]
    requests = sorted(set.intersection(*pictures))
    if not requests:
        sys.exit("error: the rounds have no request with a view.png in common")
    left_out = sorted(set.union(*pictures) - set(requests))
    if left_out:
        print(f"left out, not in every round: {', '.join(left_out)}")
    args.out.mkdir(parents=True, exist_ok=True)

    shuffle = random.SystemRandom().shuffle
    key = {}
    for request in requests:
        order = [str(r) for r in rounds]
        shuffle(order)
        key[request] = {chr(ord("A") + i): r for i, r in enumerate(order)}

    cell, gap, label = 560, 16, 44
    font = ImageFont.load_default(24)
    for page, start in enumerate(range(0, len(requests), ROWS_PER_SHEET), 1):
        rows = requests[start:start + ROWS_PER_SHEET]
        image = Image.new("RGB", (gap + len(rounds) * (cell + gap), gap + len(rows) * (cell + label + gap)), "white")
        draw = ImageDraw.Draw(image)
        for i, request in enumerate(rows):
            y = gap + i * (cell + label + gap)
            for j, (letter, folder) in enumerate(key[request].items()):
                x = gap + j * (cell + gap)
                draw.text((x, y + 4), f"{request}  {letter}", font=font, fill="black")
                view = Image.open(pathlib.Path(folder) / request / "view.png").convert("RGB")
                image.paste(view.resize((cell, cell), Image.Resampling.LANCZOS), (x, y + label))
        path = args.out / f"sheet-{page}.png"
        image.save(path)
        print(path)

    (args.out / "key.json").write_text(json.dumps(key, indent=2), encoding="utf-8")
    page = [RUBRIC.read_text(encoding="utf-8").rstrip(), "", "# Grades", ""]
    page += ["From 1 to 5, halves allowed. The notes are optional.", ""]
    for request in requests:
        page += [f"## {request}", "", "| Picture | Shape | Finish | Notes |", "| --- | --- | --- | --- |"]
        page += [f"| {letter} |  |  |  |" for letter in key[request]] + [""]
    (args.out / "grades.md").write_text("\n".join(page), encoding="utf-8")
    print(f"fill in the tables of {args.out / 'grades.md'}, then: python eval/grade.py score {args.out}")


def read_markdown(text: str) -> list[dict[str, str]]:
    """The rows of the tables under `## <request>`, whatever the columns are called."""
    rows, request = [], ""
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("#"):
            # The name ends at the first space: a translation may follow it.
            request = (line.lstrip("#").split() or [""])[0]
        cells = [cell.strip(" *") for cell in line.strip().strip("|").split("|")]
        if line.lstrip().startswith("|") and len(cells[0]) == 1 and cells[0].isalpha():
            cells += [""] * len(MARKS)
            rows.append({"line": str(number), "request": request, "picture": cells[0].upper()} | dict(zip(MARKS, cells[1:])))
    return rows


def read_csv(text: str) -> list[dict[str, str]]:
    # Spreadsheets in some languages save with semicolons and decimal commas.
    delimiter = ";" if ";" in text.splitlines()[0] else ","
    rows = csv.DictReader(text.splitlines(), delimiter=delimiter)
    return [{"line": str(number)} | row for number, row in enumerate(rows, 2)]


def score(args) -> None:
    key = json.loads((args.folder / "key.json").read_text(encoding="utf-8"))
    path = args.folder / "grades.md"
    if path.exists():
        rows = read_markdown(path.read_text(encoding="utf-8-sig"))
    else:
        path = args.folder / "grades.csv"
        rows = read_csv(path.read_text(encoding="utf-8-sig"))
    # Sheets made before the rubric call the second grade `smoothness`.
    marks_read = [name for name in (rows[0] if rows else {}) if name not in ("line", "request", "picture")]
    grades: dict[str, dict[str, list[float]]] = {}
    expected = {(request, letter) for request, letters in key.items() for letter in letters}
    for row in rows:
        place = (row["request"], row["picture"])
        where = f"error: line {row['line']} of {path.name} ({' '.join(place)})"
        if place not in expected:
            sys.exit(f"{where}: not on the sheets, or there twice")
        expected.remove(place)
        for mark in marks_read:
            try:
                value = float((row[mark] or "").replace(",", "."))
            except ValueError:
                value = 0.0
            if not 1 <= value <= 5:
                sys.exit(f"{where}: {mark} must be a number from 1 to 5, got `{row[mark]}`")
            grades.setdefault(key[place[0]][place[1]], {m: [] for m in marks_read})[mark].append(value)
    if expected:
        sys.exit(f"error: {path.name} has no line for {', '.join(' '.join(p) for p in sorted(expected))}")

    print(f"{'round':<24}" + "".join(f"{m:>12}" for m in marks_read) + f"{'requests':>10}")
    for folder in sorted(grades):
        marks = grades[folder]
        means = "".join(f"{sum(marks[m]) / len(marks[m]):>12.2f}" for m in marks_read)
        print(f"{pathlib.Path(folder).name:<24}{means}{len(marks[marks_read[0]]):>10}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)
    make = commands.add_parser("sheet", help="draw the sheets and write the tables to fill in")
    make.add_argument("rounds", nargs="+", type=pathlib.Path, help="folders of the rounds to compare")
    make.add_argument("--out", required=True, type=pathlib.Path, help="new folder for the sheets, under eval-runs/")
    make.set_defaults(run=sheet)
    read = commands.add_parser("score", help="read the filled tables and give the mean of each round")
    read.add_argument("folder", type=pathlib.Path)
    read.set_defaults(run=score)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
