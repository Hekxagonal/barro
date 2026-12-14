# Barro

A headless Rust engine that models organic shapes from structure and intent, not from vertices. Whoever models describes parts, radii and smooth junctions; the engine computes the surface. The core is a signed distance field (SDF) with smooth unions, and the mesh only appears at the end.

The focus of v1 is parts for 3D printing, driven by an agent over MCP. The full plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md).

## Status: phase 1 (language, export and MCP)

What exists:

- the language: `sphere`, `ellipsoid`, `capsule`, `sweep`, `blend`, `carve`, `mirror_x`, `flat_base` and anchors relative to other parts (`torso.top`, `head.local(0.4, 0.2, 0.9)`), with a scene, revisions and transactional eval;
- an MCP server with three tools: `eval`, `view` and `export`;
- export to STL, 3MF, GLB and OBJ, scaled to a height in millimetres;
- CPU render to a PNG with four views (front, side, three-quarter and top);
- meshing with Surface Nets;
- a live viewer in the browser, with colour by part, a log of every eval and a watch mode.

Both examples below were modelled through the MCP tools, looking at the views between steps: [examples/mushroom.barro](examples/mushroom.barro) and [examples/fish.barro](examples/fish.barro).

| | |
| --- | --- |
| ![Four views of the mushroom](docs/img/mushroom.png) | ![Four views of the fish](docs/img/fish.png) |

Not there yet: printability checks (thin walls, overhangs), cut planes and sections, a grammar file for constrained generation, rotation of parts.

## With an agent (MCP)

Build the server and register it in your MCP client as a stdio server:

```
cargo build --release -p barro-mcp
claude mcp add barro -- /path/to/barro/target/release/barro-mcp --viewer
```

The server carries the language reference in its instructions, so the agent needs nothing else. Ask for a shape and a height.

- `eval` runs a script on the scene. Errors say the line, the part and how to fix, and change nothing.
- `view` returns one image with the four views.
- `export` writes the mesh and reports its size in millimetres and whether it is watertight.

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

The extension picks the format. STL and 3MF are in millimetres with Z up and the piece sitting on the bed; OBJ is in millimetres and GLB in metres, both with Y up. `--part <NAME>` shows and exports a single part.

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
| `barro-sdf` | primitives, `smin` and the stack bytecode that evaluates the field |
| `barro-lang` | parser, AST and the construction of the SDF graph, with its errors |
| `barro-core` | scene, revisions, rollback and the event channel |
| `barro-mesh` | Surface Nets and the export to STL, 3MF, GLB and OBJ |
| `barro-render` | raymarching on the CPU |
| `barro-viewer` | local, read-only page that listens to the core's events |
| `barro-cli` | the `barro` command |
| `barro-mcp` | the MCP server, over stdio |

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

Notes for agents working on this repository are in [AGENTS.md](AGENTS.md).

## License

Apache-2.0. The viewer embeds three.js (MIT), in `crates/barro-viewer/assets/vendor`.
