"""Writes elephant-print.barro from elephant.barro.

Barro has no rotation, and its print checks take +Y as up. The head is modelled
upright, to be compared with its reference sheet, and prints lying on its flat
back. This turns every point, size and direction of the upright scene by 90
degrees about X, (x, y, z) -> (x, z, -y), and cuts the back with flat_base.
"""
import re
import sys
from pathlib import Path

here = Path(__file__).parent
src = (here / "elephant.barro").read_text()

NUM = r"\s*(-?[\d.]+)\s*"


def neg(n: str) -> str:
    if float(n) == 0:
        return "0"
    return n[1:] if n.startswith("-") else "-" + n


def point(m: re.Match) -> str:
    x, y, z = m.group(1, 2, 3)
    return f"({x}, {z}, {neg(y)})"


def anchor(m: re.Match) -> str:
    u, v, w = m.group(2, 3, 4)
    rest = m.group(5) or ""
    return f"{m.group(1)}({u}, {w}, {neg(v)}{rest})"


DIRS = {"up": "back", "down": "front", "front": "up", "back": "down"}
SIDES = {".top": ".back", ".bottom": ".front", ".front": ".top", ".back": ".bottom"}

out = []
for line in src.splitlines():
    if line.startswith("#") or not line.strip():
        continue
    name = line.split("=")[0].strip()
    if name == "wall":
        continue
    if name == "head":
        line = "head   = flat_base(face, y: 0)"
    code = line
    code = re.sub(r"(\.(?:local|surface))\(" + NUM + "," + NUM + "," + NUM + r"(,[^)]*)?\)", anchor, code)
    code = re.sub(r"(?<![\w.])\(" + NUM + "," + NUM + "," + NUM + r"\)", point, code)
    code = re.sub(r"size\[" + NUM + "," + NUM + "," + NUM + r"\]", lambda m: f"size[{m[1]}, {m[3]}, {m[2]}]", code)
    code = re.sub(r"\.(top|bottom|front|back)\b", lambda m: SIDES["." + m[1]], code)
    code = re.sub(r"(?<![\w.])(up|down|front|back)\b(?!\s*:)", lambda m: DIRS[m[1]], code)
    out.append(code)

header = (
    "# Written by to_print.py from elephant.barro: the same head lying on its flat back,\n"
    "# face up, as it prints. The wall plane is y = 0. Do not edit; edit elephant.barro.\n"
)
(here / "elephant-print.barro").write_text(header + "\n".join(out) + "\n")
print("wrote elephant-print.barro", file=sys.stderr)
