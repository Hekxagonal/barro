# Barro

A headless Rust engine that models organic shapes from structure and intent, not from vertices. Whoever models describes parts, radii and smooth junctions; the engine computes the surface. The core is a signed distance field (SDF) with smooth unions, and the mesh only appears at the end.

The focus of v1 is parts for 3D printing, driven by an agent over MCP. The full plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md).

## Status: phase 3 (sculpting)

What exists:

- the language: `sphere`, `ellipsoid`, `capsule`, `sweep`, `blend`, `carve`, `mirror_x`, `flat_base`, `hollow`, the deformations `bend`, `twist` and `taper`, the brushes `inflate`, `pinch`, `crease` and `flatten`, `noise` for surface relief, and anchors relative to other parts (`torso.top`, `head.local(0.4, 0.2, 0.9)`), with a scene, revisions and transactional eval;
- an MCP server with five tools: `eval`, `view`, `inspect`, `history` and `export`;
- print checks: loose pieces, thin walls, parts that would print in mid-air, overhangs, contact with the bed and balance;
- export to STL, 3MF, GLB and OBJ, scaled to a height in millimetres, thinned to a triangle budget where the surface is flat;
- CPU render to a PNG with four views (front, side, three-quarter and top), as lit clay, silhouette, colour by part or curvature;
- meshing with Surface Nets over a pruned grid, with Dual Contouring vertices in the exported mesh so that creases stay sharp;
- a live viewer in the browser that draws the model itself on the GPU (raymarching in WGSL, with the mesh as the fallback and for the wireframe), with the same view modes, the checks of the model, a timeline of revisions with side by side comparison, a log of every eval and a watch mode;
- a skill with the modelling workflow and proportion tables, and an agent evaluation.

Both examples below were modelled through the MCP tools, looking at the views between steps: [examples/mushroom.barro](examples/mushroom.barro) and [examples/fish.barro](examples/fish.barro).

| | |
| --- | --- |
| ![Four views of the mushroom](docs/img/mushroom.png) | ![Four views of the fish](docs/img/fish.png) |

Not there yet: cut planes and sections, a grammar file for constrained generation, rotation of parts, a uniform remesh.

## With an agent (MCP)

Build the server and register it in your MCP client as a stdio server:

```
cargo build --release -p barro-mcp
claude mcp add barro -- /path/to/barro/target/release/barro-mcp --viewer
```

The server carries the language reference in its instructions, so the agent needs nothing else. Ask for a shape and a height.

- `eval` runs a script on the scene. Errors say the line, the part and how to fix, and change nothing.
- `view` returns one image with the four views; `mode` picks `silhouette`, `parts` or `curvature` instead of the lit surface.
- `inspect` measures the model and lists what to fix before printing.
- `history` lists the revisions, compares two of them with an image, and goes back to one.
- `export` writes the mesh and reports its size in millimetres and whether it is watertight.

### Requirements

Barro is made for agents that have access to the computer where the server runs. Without that access the agent still models and sees the views, but cannot hand over the mesh: the person has to open the folder that `export` reports.

### Skill

[skills/barro/SKILL.md](skills/barro/SKILL.md) holds the workflow (main masses, silhouette, junctions, detail, print checks) and proportion tables for a human, a cartoon character and a quadruped. For Claude Code, copy the folder to `~/.claude/skills/barro`.

Exported files and the current scene (`scene.barro`) go to a new folder in the temp directory, or to `--out-dir <DIR>`. `--viewer` also opens the live page on `http://localhost:7777` (`--port` changes it); the page is only served to the same machine.

## From the command line

Needs a recent Rust (tested on 1.99).

```
cargo run --release -p barro-cli -- run examples/two-spheres.barro --viewer --watch
```

Open the address it prints (`http://localhost:7777`) and edit the file: the page updates when you save. `--open` opens the browser for you and `--port` changes the port.

To write the image and a mesh ready for a slicer:

```
cargo run --release -p barro-cli -- run examples/fish.barro --view fish.png --export fish.3mf --height 60
```

The extension picks the format. STL and 3MF are in millimetres with Z up and the piece sitting on the bed; OBJ is in millimetres and GLB in metres, both with Y up. `--part <NAME>` shows and exports a single part, `--mode silhouette` (or `parts`, `curvature`) changes what the image shows, `--inspect` prints the measures and the print checks as JSON, and `--triangles <COUNT>` sets the most triangles in the file (100000 by default, 0 keeps them all).

## The language

```
torso  = sweep(spline[(0, 0, 0), (0, 1.2, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45])
neck   = sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])
head   = ellipsoid(at: neck.end + up * 0.35, size[0.4, 0.5, 0.45])
body   = blend(torso, neck, k: 0.15) |> blend(head, k: 0.1)
eye_l  = sphere(at: head.local(0.4, 0.2, 0.9), r: 0.08)
figure = carve(body, mirror_x(eye_l), k: 0.03) |> flat_base()
```

- Each `name = ...` creates a part. Defining the same name again replaces the definition and recomputes what depends on it.
- The model is the part no other part uses.
- Parts are placed relative to each other, not by computed coordinates.
- X is to the right, Y is up and Z is to the front. Units are relative; the real size is given at export.

The full reference is short: [crates/barro-lang/spec.md](crates/barro-lang/spec.md), also printed by `barro spec`.

## Crates

| Crate | Does |
| --- | --- |
| `barro-sdf` | primitives, `smin`, deformations, brushes, noise and the stack bytecode that evaluates the field |
| `barro-lang` | parser, AST and the construction of the SDF graph, with its errors |
| `barro-core` | scene, revisions, rollback and the event channel |
| `barro-mesh` | Surface Nets, Dual Contouring vertices, decimation and the export to STL, 3MF, GLB and OBJ |
| `barro-render` | raymarching on the CPU |
| `barro-inspect` | measures and print checks, read from the field and a mesh of it |
| `barro-viewer` | local, read-only page that listens to the core's events and draws the field on the GPU |
| `barro-cli` | the `barro` command |
| `barro-mcp` | the MCP server, over stdio |

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

Notes for agents working on this repository are in [AGENTS.md](AGENTS.md).

### Agent evaluation

[eval/requests.txt](eval/requests.txt) is a fixed list of things to model. `eval/run.py` runs each one in a fresh headless Claude Code session that has only the Barro tools, and `barro eval-report` reads the logs the server leaves (`session.jsonl`): how many scripts ran without error, how many evals a model took, how often it looked at the model, whether it was exported, and the tokens written and the cost. Every session is a paid model run.

```
cargo build --release -p barro-mcp -p barro-cli
python eval/run.py --out eval-runs/first --model sonnet --only 1-5
```

A change to the language is kept only if these numbers do not get worse.

## License

Apache-2.0. The viewer embeds three.js (MIT), in `crates/barro-viewer/assets/vendor`.
