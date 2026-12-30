#!/usr/bin/env python3
"""Builds the Barro page from one commit of the repository.

    python3 page/update.py

The commit is "source" in content.json. Newer work stays off the page until
that line changes, so something half done never shows up by accident.

Read from that commit on every run: the examples (each .barro in
examples/), the 3D models, the measures and warnings of inspect, the test
counts, the mesh size, the cartoon recipes of the skill, the turnaround sheet
of the section on pictures, the images of the evaluation rounds and the commits.

critter.js is the critter maker; critter_test.mjs compares it with the engine.

Text written by hand lives in content.json. If the state of a phase changes in
docs/status.md, the script says so, and that file needs a review.

Needs git with the full history, cargo and Pillow (pip install pillow). It
writes to page/dist; .github/workflows/pages.yml runs it and puts the result on
GitHub Pages.
"""
import argparse, base64, html, json, os, re, struct, subprocess, sys, tarfile, tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
ORDER = ["girl", "pig", "lion", "wizard-from-picture", "bear-from-picture", "puppy-from-picture", "dragon-from-picture",
         "dragon-sitting-from-picture", "dragon", "wizard", "octopus", "mud-monster", "turtle", "mouse",
         "fish", "mushroom", "two-spheres", "figure"]
COVER = "girl"   # the model at the top of the page
TRIANGLES = 9000    # per model on the page; a normal export allows 100,000
DETAIL = {"girl": 40000}   # a model whose strands 9,000 triangles melt together
HEIGHT = 60         # mm


def run(*args, cwd=None, env=None):
    p = subprocess.run([str(a) for a in args], cwd=cwd, env=env, capture_output=True, text=True)
    if p.returncode:
        sys.exit(f"failed: {' '.join(map(str, args))}\n{p.stdout}\n{p.stderr}")
    return p.stdout


def b64(data):
    return base64.b64encode(data).decode()


def read_glb(path):
    """Compact mesh: 16-bit positions, 8-bit normals, 16-bit indices."""
    b = path.read_bytes()
    n = struct.unpack_from("<I", b, 12)[0]
    g, start = json.loads(b[20:20 + n]), 28 + n
    prim = g["meshes"][0]["primitives"][0]

    def read(i, fmt, per):
        a = g["accessors"][i]
        v = g["bufferViews"][a["bufferView"]]
        return struct.unpack_from(f"<{a['count'] * per}{fmt}", b, start + v["byteOffset"])

    p = read(prim["attributes"]["POSITION"], "f", 3)
    nor = read(prim["attributes"]["NORMAL"], "f", 3)
    idx = read(prim["indices"], "I", 1)
    if max(idx) > 65535:
        sys.exit(f"{path.name}: too many vertices for the page")
    c = [(min(p[e::3]) + max(p[e::3])) / 2 for e in range(3)]
    s = max(abs(v - c[i % 3]) for i, v in enumerate(p)) or 1
    radius = max(sum((p[i + e] - c[e]) ** 2 for e in range(3)) for i in range(0, len(p), 3)) ** .5
    q = [round((v - c[i % 3]) / s * 32767) for i, v in enumerate(p)]
    m = [max(-127, min(127, round(v * 127))) for v in nor]
    return {"s": s, "r": radius,
            "p": b64(struct.pack(f"<{len(q)}h", *q)),
            "n": b64(struct.pack(f"<{len(m)}b", *m)),
            "i": b64(struct.pack(f"<{len(idx)}H", *idx))}


def warnings(m):
    """Short version of what inspect measured."""
    out = []
    base, islands = m["base"], m["overhang"]["island_count"]
    if base["contact_share"] < .03:
        out.append("Very little of it touches the print bed: cut higher with flat_base, or add a foot.")
    if islands:
        out.append(f"{islands} place{'s' if islands > 1 else ''} would start printing in mid-air: expect supports.")
    if len(m["pieces"]) > 1:
        out.append(f"{len(m['pieces'])} loose pieces.")
    if len(m.get("issues", [])) > len(out):
        out.append("inspect lists more: run with --inspect to see everything.")
    return out


def main():
    ap = argparse.ArgumentParser(description="Builds the Barro page from the repository.")
    ap.add_argument("--repo", default=HERE.parent, type=Path, help="folder of the barro repository")
    ap.add_argument("--out", default=HERE / "dist", type=Path, help="folder for the finished page")
    a = ap.parse_args()
    repo, out = a.repo.resolve(), a.out.resolve()
    (out / "img").mkdir(parents=True, exist_ok=True)
    content = json.loads((HERE / "content.json").read_text("utf-8"))

    source = content["source"]
    meshes, examples = {}, []

    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        # A copy of the source commit, without its history.
        src, tar = t / "src", t / "src.tar"
        src.mkdir()
        run("git", "archive", "--output", tar, source, cwd=repo)
        with tarfile.open(tar) as f:
            f.extractall(src, filter="data")
        print(f"building the engine at {source}...")
        run("cargo", "build", "--release", "-p", "barro-cli", cwd=src,
            env={**os.environ, "CARGO_TARGET_DIR": str(repo / "target/page")})
        barro = repo / "target/page/release/barro"

        def export(script, name):
            target = t / f"{name}.glb"
            text = run(barro, "run", script, "--export", target, "--height", HEIGHT,
                       "--triangles", DETAIL.get(name, TRIANGLES), "--inspect")
            meshes[name] = read_glb(target)
            return json.loads(text[text.index("\n{") + 1:text.rindex("}") + 1])

        files = {f.stem: f for f in sorted((src / "examples").glob("*.barro"))}
        for name in [n for n in ORDER if n in files] + [n for n in files if n not in ORDER]:
            m = export(files[name], name)
            info = content["examples"].get(name)
            if not info:
                print(f"warning: new example '{name}' has no title in content.json")
                info = {"title": name, "note": ""}
            examples.append({"id": name, **info, "code": files[name].read_text("utf-8").strip(),
                             "mm": m["size_mm"], "cm3": m["volume_cm3"],
                             "wall": m["wall"]["min_mm"], "warnings": warnings(m)})
            print("model:", name)

        # The rabbit of the section for people who are new: a real answer to that
        # request, kept as a scene of the mesh tests and not among the examples.
        export(src / "crates/barro-mesh/tests/scenes/rabbit.barro", "rabbit")

        # The cartoon recipes: the first code blocks under "Recipes" in the skill.
        skill = (src / "skills/barro/SKILL.md").read_text("utf-8")
        blocks = re.findall(r"^```\n(.*?)^```", skill.split("\n## Recipes\n")[1].split("\n## ")[0], re.M | re.S)
        for i, (info, code) in enumerate(zip(content["cartoon"]["recipes"], blocks)):
            script = t / f"recipe{i}.barro"
            script.write_text(code, "utf-8")
            export(script, f"recipe{i}")
            info["code"] = code.strip()
            if info["model"] not in code:
                print(f"warning: recipe {i} of the skill is no longer '{info['model']}'; review content.json")
        print("cartoon recipes:", len(content["cartoon"]["recipes"]))

        # The sculpting sequence: each step adds lines and swaps the ending.
        sculpt, lines = content["sculpt"], ""
        for i, step in enumerate(sculpt["steps"]):
            lines += step["adds"] + "\n"
            script = t / f"step{i}.barro"
            script.write_text("\n".join(sculpt["base"]) + "\n" + lines + "\n".join(step["ending"]) + "\n", "utf-8")
            export(script, f"step{i}")
        print("sculpting sequence:", len(sculpt["steps"]), "steps")

        stl = t / "mushroom.stl"
        run(barro, "run", src / "examples/mushroom.barro", "--export", stl, "--height", HEIGHT)
        mesh = {"label": "Now", "triangles": struct.unpack("<I", stl.read_bytes()[80:84])[0],
                "mb": round(stl.stat().st_size / 1e6, 1)}
        status = (src / "docs/status.md").read_text("utf-8")
        # The turnaround sheet of the section on pictures, and its two models.
        picture = content["picture"]
        sheet = Image.open(src / picture["sheet"]).convert("RGB")
        sheet.thumbnail((1376, 1376))
        sheet.save(out / "img/sheet.jpg", quality=86)
        picture["size"] = list(sheet.size)
        for name in [COVER] + [side["model"] for side in picture["sides"]]:
            if name not in meshes:
                sys.exit(f"examples/{name}.barro is missing at {source}; the page needs it")
        sheets = [Image.open(src / f"docs/img/eval-{name}.png").convert("RGB") for name in ("engines", "models")]

    # Tests at the end of each phase and at the source commit.
    def tests(c):
        text = subprocess.run(["git", "grep", "-hE", r"^\s*#\[(tokio::)?test", c, "--", "*.rs"],
                              cwd=repo, capture_output=True, text=True).stdout
        return len(text.splitlines())

    for f in content["phases"]:
        if f.get("commit"):
            f["tests"] = tests(f["commit"])
            if not f["tests"]:
                print(f"warning: commit {f['commit']} is missing; clone with the full history")

    states = re.findall(r"^\| (\d) · [^|]+\| ([^|]+) \|$", status, re.M)
    for (n, now), f in zip(states, content["phases"]):
        if now.strip() != f["status_md"]:
            print(f"warning: phase {n} changed in docs/status.md ('{now.strip()}'); review content.json")

    # Crops of the comparison sheets: four requests in four rounds, and the
    # hand, which only the second round has.
    engines, models = sheets
    if (engines.size, models.size) == ((1864, 2694), (946, 3238)):
        def crop(sheet, row, x, col):
            y = 356 + 544 * row
            sheet.crop((x + 2, y + 2, x + 428, y + 426)).save(out / f"img/r{row}{col}.jpg", quality=86)

        for row in range(4):
            for col, x in enumerate((36, 480, 954, 1398)):
                crop(engines, row, x, col)
        for col, x in ((1, 36), (3, 480)):
            crop(models, 4, x, col)
    else:
        print("warning: the comparison sheets changed size; check the crops")

    log = run("git", "log", "--format=%h\t%ad\t%s", "--date=format:%b %d, %Y", source, cwd=repo).strip().split("\n")
    commits = [dict(zip(("h", "d", "s"), line.split("\t", 2))) for line in log]
    data = {**content, "cover": COVER, "examples": examples, "commits": commits[:40], "tests": tests(source),
            "mesh": content["mesh"] + [mesh]}

    page = (HERE / "template.html").read_text("utf-8")
    for key, value in {
        "COMMIT": commits[0]["h"], "DATE": commits[0]["d"],
        "CRITTER": (HERE / "critter.js").read_text("utf-8"),
        "SCRIPT": html.escape(Path(__file__).read_text("utf-8")),
        "DATA": json.dumps(data, ensure_ascii=False).replace("<", "\\u003c"),
    }.items():
        page = page.replace("{{" + key + "}}", value)
    (out / "index.html").write_text(page, "utf-8")
    (out / "models.json").write_text(json.dumps(meshes), "utf-8")
    print(f"done: {out} (commit {commits[0]['h']}, {len(examples)} examples)")


if __name__ == "__main__":
    main()
