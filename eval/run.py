#!/usr/bin/env python3
"""Agent evaluation of Barro.

Runs each request of `requests.txt` in a fresh headless Claude Code session
that has only the Barro MCP tools, and none of the settings, memories or
instruction files (CLAUDE.md, AGENTS.md) of this machine, each in its own output folder, then prints
the report of `barro eval-report`.

    python eval/run.py --out eval-runs/v0.2 --model sonnet
    python eval/run.py --out eval-runs/v0.2 --only 1-3 --dry-run

A line of the list may carry a reference picture and the true views of its
figures, `a mouse | references/mouse.png=front,right,back` (the path is taken
from the folder of the list). The picture is copied into the folder of the
session and the agent is told its name, not its views.

A line may instead carry a model made elsewhere to build on,
`a head of hair for the man | meshes/man.stl` (an STL, an OBJ or a GLB). It is
copied into the folder of the session, where `mesh("man.stl")` finds it, and
the agent is told its name and that `--height` is the height of that model.

Every session is a paid model run: `--dry-run` shows the commands instead.
Build first: `cargo build --release -p barro-mcp -p barro-cli`.
"""

import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TOOLS = ",".join(f"mcp__barro__{t}" for t in ("eval", "view", "inspect", "history", "export", "reference", "guide"))
PROMPT = (
    "Model {request} with the Barro tools, to be 3D printed {height} mm tall. {pictures}"
    "Work as the server's instructions say, export it as 3MF when it is ready, "
    "then stop and say in two lines what you made."
)


# What keeps a session to itself: no built-in tools, no settings files (they
# also bring in CLAUDE.md, AGENTS.md, plugins and hooks) and no memory.
# For a request that builds on a model made elsewhere: the height is that of the model.
PROMPT_MESH = (
    "Model {request} with the Barro tools. The model to build on is in {mesh}: read it with `mesh`, "
    "build on it and do not model it again. It is {height} mm tall when printed, and what you make is printed with it. "
    "Work as the server's instructions say, export what you made as 3MF when it is ready, "
    "then stop and say in two lines what you made."
)
MESHES = (".stl", ".obj", ".glb")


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


def parse(line: str, folder: pathlib.Path) -> tuple[str, pathlib.Path | None, list[str]]:
    """A line of the list: the request and, when it has one, its picture and the true views."""
    request, _, reference = (piece.strip() for piece in line.partition("|"))
    if not reference:
        return request, None, []
    if reference.lower().endswith(MESHES):
        path = (folder / reference).resolve()
        if not path.is_file():
            sys.exit(f"error: the mesh of `{request}` is not at {path}")
        return request, path, []
    picture, _, views = reference.rpartition("=")
    if not picture or not views:
        sys.exit(f"error: `{line}` should end in picture=views, such as references/mouse.png=front,right,back")
    path = (folder / picture).resolve()
    if not path.is_file():
        sys.exit(f"error: the picture of `{request}` is not at {path}")
    return request, path, [view.strip() for view in views.split(",")]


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
        request, picture, views = parse(requests[i], args.requests.resolve().parent)
        folder = out / f"{i + 1:02d}-{re.sub(r'[^a-z0-9]+', '-', request.lower()).strip('-')[:40]}"
        folders.append(folder)
        mesh = picture if picture and picture.suffix.lower() in MESHES else None
        if mesh:
            picture = None
            prompt = PROMPT_MESH.format(request=request, height=args.height, mesh=mesh.name)
        else:
            prompt = PROMPT.format(request=request, height=args.height,
                                   pictures=f"Pictures of it are in {picture.name}. " if picture else "")
        config = {"mcpServers": {"barro": {"command": str(server), "args": ["--out-dir", str(folder)]}}}
        command = [
            "claude", "-p", prompt,
            "--model", args.model,
            "--mcp-config", json.dumps(config),
            *ISOLATION,
            "--allowedTools", TOOLS,
            "--output-format", "json",
            "--max-budget-usd", str(args.budget),
            "--no-session-persistence",
        ]
        if args.skill:
            # From a file: the skill is longer than a command line of Windows may be.
            skill = args.skill.read_text(encoding="utf-8")
            out.mkdir(parents=True, exist_ok=True)
            (out / "skill.md").write_text(skill.split("---", 2)[2], encoding="utf-8")
            command += ["--append-system-prompt-file", str(out / "skill.md")]
        if args.dry_run:
            print(" ".join(json.dumps(part) if " " in part else part for part in command[:5]), *(part or '""' for part in ISOLATION), "...")
            continue
        if (folder / "claude.json").is_file():
            print(f"[{i + 1}] {request}: already run, skipped")
            continue
        folder.mkdir(parents=True, exist_ok=True)
        if mesh:
            # In the output folder of the server, where the scene of the session reads it from.
            shutil.copy(mesh, folder / mesh.name)
        if picture:
            # In the output folder of the server, where a relative path is looked for first; the
            # true views are for the report, in a file the session has no tool to read.
            shutil.copy(picture, folder / picture.name)
            (folder / "reference.json").write_text(json.dumps({"file": picture.name, "views": views}), encoding="utf-8")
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
            if picture:
                # The final model over the true views, for a person to look at.
                done = subprocess.run([str(cli), "run", str(scene), "--reference", f"{folder / picture.name}={','.join(views)}",
                                       "--view", str(folder / "match.png"), "--mode", "match"],
                                      capture_output=True, text=True, encoding="utf-8")
                (folder / "match.txt").write_text(done.stdout + done.stderr, encoding="utf-8")

    if args.dry_run or not folders:
        return 0
    return subprocess.run([str(cli), "eval-report", str(out)]).returncode


if __name__ == "__main__":
    sys.exit(main())
