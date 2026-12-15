"""Builds the comparison sheets of the README from the rounds in eval-runs/.

Run from anywhere, after `cargo build --release -p barro-cli` (needs Pillow):
    python eval/compare.py

It only reads rounds that were already run; it starts no model session. To show
a new round, add it to ROUNDS and to the pairs at the end of this file.
"""
import re
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
RUNS = ROOT / "eval-runs"
OUT = ROOT / "docs" / "img"
BARRO = ROOT / "target" / "release" / ("barro.exe" if sys.platform == "win32" else "barro")

# Round folder: the model that drove, the engine and the commit it was built from.
ROUNDS = {
    "detail": ("Sonnet", "Phase 2", "9f6ea6a"),
    "phase3-widen": ("Sonnet", "Phase 3", "d70b632"),
    "phase2-opus": ("Opus", "Phase 2", "9f6ea6a"),
    "phase3-opus": ("Opus", "Phase 3", "d70b632"),
}
REQUESTS = [
    ("01-a-stylised-mushroom", "1 · a stylised mushroom"),
    ("02-a-chubby-fish", "2 · a chubby fish"),
    ("03-a-sitting-cat", "3 · a sitting cat"),
    ("04-a-standing-dog", "4 · a standing dog"),
    ("05-an-open-hand", "5 · an open hand"),
]
SCULPT = re.compile(r"\b(bend|twist|taper|inflate|pinch|crease|flatten|noise)\(")

INK, SOFT, LINE, PAPER = (28, 28, 30), (105, 105, 112), (222, 222, 226), (255, 255, 255)
TINT = {"Sonnet": (232, 240, 250), "Opus": (250, 238, 226), "Phase 2": (236, 240, 232), "Phase 3": (244, 234, 244)}


def font(size, bold=False):
    for name in ("segoeuib.ttf", "DejaVuSans-Bold.ttf") if bold else ("segoeui.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default(size)


def report(round_name):
    text = subprocess.run([str(BARRO), "eval-report", str(RUNS / round_name)],
                          capture_output=True, text=True, check=True).stdout
    rows = {}
    for line in text.splitlines():
        m = re.match(r"(\d\d-\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\w+)\s+([\d.]+)\s+(\d+)\s+([\d.]+)", line)
        if m:
            rows[m[1]] = dict(evals=int(m[2]), clean=int(m[3]), looks=int(m[4]), inspects=int(m[5]),
                              exported=m[6], minutes=float(m[7]), tokens=int(m[8]), usd=float(m[9]))
    total = dict(
        clean=re.search(r"without error: (\d+ of \d+)", text)[1],
        evals=re.search(r"([\d.]+) evals per session", text)[1],
        tokens=re.search(r"(\d+) tokens written", text)[1],
        usd=re.search(r"([\d.]+) USD", text)[1],
    )
    for name, row in rows.items():
        scene = (RUNS / round_name / name / "scene.barro").read_text(encoding="utf-8")
        lines = [l for l in scene.splitlines() if l.strip() and not l.strip().startswith("#")]
        ops = {}
        for op in SCULPT.findall(scene):
            ops[op] = ops.get(op, 0) + 1
        row["lines"] = len(lines)
        row["ops"] = ", ".join(f"{n}× {op}" for op, n in sorted(ops.items())) or "none"
    return rows, total


def sheet(path, title, subtitle, groups, notes):
    """groups: [(group label, tint key, [round, round])]; columns keep that order."""
    cell, gap, group_gap, left, pad = 430, 14, 44, 0, 36
    cap_h, head_h, band_h, row_label_h = 62, 132, 40, 34
    columns = [(g, r) for g in groups for r in g[2]]
    width = pad * 2 + len(columns) * cell + (len(columns) - len(groups)) * gap + (len(groups) - 1) * group_gap
    top = 150
    body_top = top + band_h + head_h
    row_h = row_label_h + cell + cap_h + 18
    notes_h = 40 + 30 * len(notes)
    height = body_top + len(REQUESTS) * row_h + notes_h + pad
    img = Image.new("RGB", (width, height), PAPER)
    d = ImageDraw.Draw(img)
    d.text((pad, 34), title, font=font(40, True), fill=INK)
    d.text((pad, 92), subtitle, font=font(21), fill=SOFT)

    data = {r: report(r) for r in ROUNDS}
    xs, x = {}, pad
    for gi, (label, tint, rounds) in enumerate(groups):
        x0 = x
        for r in rounds:
            xs[(gi, r)] = x
            x += cell + gap
        x -= gap
        d.rounded_rectangle((x0, top, x, top + band_h - 6), 8, fill=TINT[tint])
        d.text(((x0 + x) / 2, top + (band_h - 6) / 2), label, font=font(21, True), fill=INK, anchor="mm")
        x += group_gap

    for (gi, r), cx in xs.items():
        model, phase, commit = ROUNDS[r]
        vary = phase if groups[gi][1] in ("Sonnet", "Opus") else model
        t = data[r][1]
        y = top + band_h + 6
        d.text((cx, y), vary, font=font(27, True), fill=INK)
        d.text((cx, y + 40), f"round {r} · engine {commit}", font=font(17), fill=SOFT)
        d.text((cx, y + 66), f"{t['clean']} scripts ran · {t['evals']} evals a session", font=font(17), fill=INK)
        d.text((cx, y + 90), f"{t['tokens']} tokens written · {t['usd']} USD a session", font=font(17), fill=INK)

    for ri, (folder, label) in enumerate(REQUESTS):
        y = body_top + ri * row_h
        d.line((pad, y, width - pad, y), fill=LINE, width=1)
        d.text((pad, y + 6), label, font=font(19, True), fill=INK)
        for (gi, r), cx in xs.items():
            view = Image.open(RUNS / r / folder / "view.png").convert("RGB").resize((cell, cell), Image.LANCZOS)
            img.paste(view, (cx, y + row_label_h))
            d.rectangle((cx, y + row_label_h, cx + cell - 1, y + row_label_h + cell - 1), outline=LINE)
            row = data[r][0][folder]
            failed = row["evals"] - row["clean"]
            first = f"{row['evals']} eval" + ("s" if row["evals"] != 1 else "") + (f" ({failed} failed)" if failed else "") + \
                    f" · {row['looks']} look" + ("s" if row["looks"] != 1 else "") + f" · {row['lines']} lines · {row['usd']:.2f} USD"
            cy = y + row_label_h + cell + 8
            d.text((cx, cy), first, font=font(16), fill=INK)
            d.text((cx, cy + 24), f"sculpting: {row['ops']}", font=font(16), fill=SOFT)

    y = body_top + len(REQUESTS) * row_h + 10
    d.line((pad, y, width - pad, y), fill=LINE, width=1)
    for i, note in enumerate(notes):
        d.text((pad, y + 16 + 30 * i), note, font=font(18), fill=SOFT)
    img.quantize(256, dither=Image.Dither.NONE).save(path, optimize=True)
    print(path.relative_to(ROOT).as_posix(), img.size)


NOTES = [
    "Each frame holds the four views the agent sees: front, side, three-quarter, top. One session per request, 60 mm tall, with --skill.",
    "eval = a script sent to the engine · look = a picture asked for · lines = length of the final script · sculpting = deformations and brushes in it.",
    "The counts are not a grade: a person grades shape. One session per request is a small sample; one odd model is within the spread of two equal runs.",
]

sheet(OUT / "eval-models.png",
      "Sonnet and Opus",
      "Same engine, same requests; only the model that drives changes. Compare inside each pair.",
      [("Phase 2 engine", "Phase 2", ["detail", "phase2-opus"]),
       ("Phase 3 engine", "Phase 3", ["phase3-widen", "phase3-opus"])],
      NOTES)
sheet(OUT / "eval-phases.png",
      "Phase 2 and phase 3",
      "Same model, same requests; only the engine changes (phase 3 adds deformations and brushes). Compare inside each pair.",
      [("Sonnet", "Sonnet", ["detail", "phase3-widen"]),
       ("Opus", "Opus", ["phase2-opus", "phase3-opus"])],
      NOTES)
