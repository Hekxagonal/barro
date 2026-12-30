#!/usr/bin/env python3
"""Blind grading of evaluation rounds, by a person.

    python eval/grade.py sheet --out eval-runs/grades-1 eval-runs/detail eval-runs/phase3-widen
    python eval/grade.py score eval-runs/grades-1
    python eval/grade.py page --out eval-runs/grades-2 eval-runs/detail eval-runs/phase3-widen

`sheet` draws the same request of every round side by side, under the letters
A, B, ... in an order that changes from row to row, and writes `grades.md`: the
rubric followed by one empty table per request. Fill in shape and finish from 1
to 5, then `score` opens the key and gives the mean of each round. Do not open
`key.json` before grading. Folders with a `grades.csv`, from before, still score.

`page` asks for the same grades on the grading page of the viewer instead:
every request on one page, a row for each, its models side by side in 3D under
the same letters. It starts `barro-mcp --viewer`, prints the address, waits for
"Send to the agent" with every grade given and writes `grades.md`, which
`score` reads as before. The page keeps what was filled in if it is reloaded.

It reads rounds already run and starts no model session. `sheet` needs Pillow.
"""

import argparse
import csv
import json
import pathlib
import random
import re
import subprocess
import sys
import time

ROWS_PER_SHEET = 5
MARKS = ("shape", "finish")
RUBRIC = pathlib.Path(__file__).resolve().parent / "rubric.md"
ROOT = pathlib.Path(__file__).resolve().parent.parent
# What the page shows under each grade; the whole rubric is in eval/rubric.md.
MEANS = {
    "shape": "Is it the thing asked for, and well made? 1 not recognisable or broken, 2 only once you know "
             "the request, 3 a draft, 4 recognisable at once with small flaws, 5 a finished figure.",
    "finish": "Does the surface look as it was meant to? 1 accidents all over, 2 several clear ones, "
              "3 one or two clear ones, 4 only small ones, 5 every edge, groove and junction looks meant.",
}


def shuffled_key(rounds, requests) -> dict:
    """Which round is behind each letter, in an order that changes with the request."""
    shuffle = random.SystemRandom().shuffle
    key = {}
    for request in requests:
        order = [str(r) for r in rounds]
        shuffle(order)
        key[request] = {chr(ord("A") + i): r for i, r in enumerate(order)}
    return key


def asked(folder: pathlib.Path, requests: pathlib.Path | None) -> str:
    """The request in full; the name of the folder cuts long ones."""
    number = re.match(r"\d+", folder.name)
    if requests and number:
        lines = requests.read_text(encoding="utf-8").splitlines()
        lines = [line.strip() for line in lines if line.strip() and not line.startswith("#")]
        if int(number.group()) <= len(lines):
            # Without the reference picture a line may end in.
            return lines[int(number.group()) - 1].partition("|")[0].strip()
    return folder.name


class Server:
    """`barro-mcp --viewer` over stdio, as an MCP client would drive it."""

    def __init__(self, binary: pathlib.Path, out_dir: pathlib.Path, port: int):
        self.child = subprocess.Popen(
            [str(binary), "--out-dir", str(out_dir), "--viewer", "--port", str(port)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        self.next_id = 0
        self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                    "clientInfo": {"name": "grade.py", "version": "0"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message: dict) -> None:
        self.child.stdin.write(json.dumps(message) + "\n")
        self.child.stdin.flush()

    def request(self, method: str, params: dict) -> dict:
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        while True:
            line = self.child.stdout.readline()
            if not line:
                sys.exit("error: the server closed; is the port taken? try --port")
            message = json.loads(line)
            if message.get("id") == self.next_id:
                if message.get("error"):
                    sys.exit(f"error: {message['error']}")
                return message["result"]

    def grade(self, **arguments) -> str:
        result = self.request("tools/call", {"name": "grade", "arguments": arguments})
        text = "\n".join(c["text"] for c in result["content"] if c.get("type") == "text")
        if result.get("isError"):
            sys.exit(text)
        return text


def page(args) -> None:
    rounds = [r.resolve() for r in args.rounds]
    # One round alone is graded too: a row then has one model.
    if len(set(rounds)) < len(rounds):
        sys.exit("error: the same round is given twice")
    binary = next((p for p in (args.bin / "barro-mcp.exe", args.bin / "barro-mcp") if p.exists()), None)
    if not binary:
        sys.exit(f"error: no barro-mcp in {args.bin}; build it with cargo build --release, or give --bin")
    scenes = [{p.parent.name for p in r.glob("*/scene.barro")} for r in rounds]
    requests = sorted(set.intersection(*scenes))
    if not requests:
        sys.exit("error: the rounds have no request with a scene.barro in common")
    args.out.mkdir(parents=True, exist_ok=True)
    key_path, grades_path = args.out / "key.json", args.out / "grades.md"
    if key_path.exists():
        key = json.loads(key_path.read_text(encoding="utf-8"))
        if sorted(key) != requests or any(sorted(key[r].values()) != sorted(map(str, rounds)) for r in key):
            sys.exit(f"error: {args.out} holds the key of other rounds; use another folder")
    else:
        key = shuffled_key(rounds, requests)
        key_path.write_text(json.dumps(key, indent=2), encoding="utf-8")
    if read_markdown(grades_path.read_text(encoding="utf-8")) if grades_path.exists() else False:
        sys.exit(f"error: {args.out} already holds grades; use another folder")

    # One sheet with everything: a row for each request, its models under the letters.
    titles = {request: asked(pathlib.Path(rounds[0]) / request, args.requests) for request in requests}
    models = [{"name": letter, "group": f"{number}. {titles[request]}",
               "file": str(pathlib.Path(folder) / request / "scene.barro")}
              for number, request in enumerate(requests, 1) for letter, folder in key[request].items()]
    server = Server(binary, args.out / "server", args.port)
    try:
        text = server.grade(models=models, title=f"{len(requests)} requests, {len(rounds)} models each",
                            grades=[{"name": m, "description": MEANS[m]} for m in MARKS])
        print(text.splitlines()[0], flush=True)
        seen = ""
        while True:
            text = server.grade(wait_s=3600)
            if not text.startswith("the user graded") or text == seen:
                # An answer stays up until it is sent again: do not ask in a tight loop.
                time.sleep(2)
                continue
            seen = text
            answer = json.loads(text.splitlines()[-1])
            missing = [f"{m['group']} {m['name']}" for m in answer["models"] if None in m["grades"].values()]
            if not missing:
                break
            print(f"sent with {len(missing)} models not graded, waiting for the rest: {'; '.join(missing)}", flush=True)
        clean = lambda s: " ".join(s.split()).replace("|", "/")
        lines = ["# Grades", "", "From the grading page; the rubric is eval/rubric.md."]
        graded = iter(answer["models"])
        for request in requests:
            lines += ["", f"## {request}", "", "| Picture | Shape | Finish | Notes |", "| --- | --- | --- | --- |"]
            for _ in key[request]:
                m = next(graded)
                marks = " | ".join(f"{m['grades'][k]:g}" for k in MARKS)
                lines.append(f"| {m['name']} | {marks} | {clean(m['note'])} |")
        if answer["comment"].strip():
            lines += ["", f"Comment: {clean(answer['comment'])}"]
        grades_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    finally:
        server.child.kill()
    print(f"done: python eval/grade.py score {args.out}")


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

    key = shuffled_key(rounds, requests)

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
    live = commands.add_parser("page", help="ask for the grades on the grading page of the viewer, in 3D")
    live.add_argument("rounds", nargs="+", type=pathlib.Path, help="folders of the rounds to grade, one or more")
    live.add_argument("--out", required=True, type=pathlib.Path, help="folder for the grades, under eval-runs/")
    live.add_argument("--bin", type=pathlib.Path, default=ROOT / "target" / "release", help="folder with barro-mcp")
    live.add_argument("--requests", type=pathlib.Path,
                      help="the file the rounds were run with, to show each request in full")
    live.add_argument("--port", type=int, default=7781, help="port of the grading page (default: 7781)")
    live.set_defaults(run=page)
    read = commands.add_parser("score", help="read the filled tables and give the mean of each round")
    read.add_argument("folder", type=pathlib.Path)
    read.set_defaults(run=score)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
