#!/usr/bin/env python3
"""Agent evaluation of Barro.

Runs each request of `requests.txt` in a fresh headless Claude Code session
that has only the Barro MCP tools, and none of the settings, memories or
instruction files (CLAUDE.md, AGENTS.md) of this machine, each in its own output folder, then prints
the report of `barro eval-report`.

    python eval/run.py --out eval-runs/v0.2 --model sonnet
    python eval/run.py --out eval-runs/v0.2 --only 1-3 --dry-run

Every session is a paid model run: `--dry-run` shows the commands instead.
Build first: `cargo build --release -p barro-mcp -p barro-cli`.
"""

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TOOLS = ",".join(f"mcp__barro__{t}" for t in ("eval", "view", "inspect", "history", "export"))
PROMPT = (
    "Model {request} with the Barro tools, to be 3D printed {height} mm tall. "
    "Work as the server's instructions say, export it as 3MF when it is ready, "
    "then stop and say in two lines what you made."
)


# What keeps a session to itself: no built-in tools, no settings files (they
# also bring in CLAUDE.md, AGENTS.md, plugins and hooks) and no memory.
ISOLATION = ["--setting-sources", "", "--tools", "", "--strict-mcp-config"]
ISOLATED_ENV = {"CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1"}


def binary(name: str, folder: pathlib.Path | None) -> pathlib.Path:
    suffix = ".exe" if sys.platform == "win32" else ""
    for place in [folder] if folder else [ROOT / "target" / "release", ROOT / "target" / "debug"]:
        path = place.resolve() / f"{name}{suffix}"
        if path.is_file():
            return path
    sys.exit(f"error: {name} is not in {folder}" if folder else f"error: {name} is not built. Run: cargo build --release -p barro-mcp -p barro-cli")


def selection(spec: str | None, count: int) -> list[int]:
    if not spec:
        return list(range(count))
    picked: set[int] = set()
    for piece in spec.split(","):
        first, _, last = piece.partition("-")
        picked.update(range(int(first) - 1, int(last or first)))
    return sorted(i for i in picked if 0 <= i < count)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", required=True, type=pathlib.Path, help="folder for this round, one subfolder per request")
    parser.add_argument("--model", default="sonnet", help="model of the sessions (default: sonnet)")
    parser.add_argument("--height", default=60, type=int, help="print height asked for, in mm (default: 60)")
    parser.add_argument("--only", help="requests to run, by number: 3 or 1-5 or 2,7,9")
    parser.add_argument("--requests", type=pathlib.Path, default=ROOT / "eval" / "requests.txt",
                        help="file with one request per line (default: eval/requests.txt)")
    parser.add_argument("--budget", default=2.0, type=float, help="most to spend on one session, in USD (default: 2)")
    parser.add_argument("--skill", nargs="?", type=pathlib.Path, const=ROOT / "skills" / "barro" / "SKILL.md",
                        help="give the sessions a skill as extra instructions (default: skills/barro/SKILL.md)")
    parser.add_argument("--bin", type=pathlib.Path,
                        help="folder with the barro and barro-mcp to use, to run another version of the engine")
    parser.add_argument("--dry-run", action="store_true", help="print the commands and run nothing")
    args = parser.parse_args()
    # What a failed session says may not fit the code page of the console.
    sys.stdout.reconfigure(errors="replace")

    lines = args.requests.read_text(encoding="utf-8").splitlines()
    requests = [line.strip() for line in lines if line.strip() and not line.startswith("#")]
    server, cli = binary("barro-mcp", args.bin), binary("barro", args.bin)
    out = args.out.resolve()
    folders = []

    for i in selection(args.only, len(requests)):
        request = requests[i]
        folder = out / f"{i + 1:02d}-{re.sub(r'[^a-z0-9]+', '-', request.lower()).strip('-')[:40]}"
        folders.append(folder)
        config = {"mcpServers": {"barro": {"command": str(server), "args": ["--out-dir", str(folder)]}}}
        command = [
            "claude", "-p", PROMPT.format(request=request, height=args.height),
            "--model", args.model,
            "--mcp-config", json.dumps(config),
            *ISOLATION,
            "--allowedTools", TOOLS,
            "--output-format", "json",
            "--max-budget-usd", str(args.budget),
            "--no-session-persistence",
        ]
        if args.skill:
            skill = args.skill.read_text(encoding="utf-8")
            command += ["--append-system-prompt", skill.split("---", 2)[2]]
        if args.dry_run:
            print(" ".join(json.dumps(part) if " " in part else part for part in command[:5]), *(part or '""' for part in ISOLATION), "...")
            continue
        if (folder / "claude.json").is_file():
            print(f"[{i + 1}] {request}: already run, skipped")
            continue
        folder.mkdir(parents=True, exist_ok=True)
        print(f"[{i + 1}] {request} ...", flush=True)
        # Run from an empty folder: the session has no business in this repository.
        with tempfile.TemporaryDirectory(prefix="barro-eval-") as empty:
            done = subprocess.run(command, cwd=empty, env=os.environ | ISOLATED_ENV, capture_output=True, text=True, encoding="utf-8")
        (folder / "claude.json").write_text(done.stdout or "{}", encoding="utf-8")
        if done.returncode != 0:
            print(f"    the session failed: {done.stderr.strip()[:300]}")
        scene = folder / "scene.barro"
        if scene.is_file():
            # One picture per request, to grade shape and smoothness side by side.
            subprocess.run([str(cli), "run", str(scene), "--view", str(folder / "view.png"), "--size", "384"],
                           capture_output=True)

    if args.dry_run or not folders:
        return 0
    return subprocess.run([str(cli), "eval-report", str(out)]).returncode


if __name__ == "__main__":
    sys.exit(main())
