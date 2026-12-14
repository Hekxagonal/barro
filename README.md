# Barro

A headless Rust engine that models organic shapes from structure and intent, not from vertices. Whoever models describes parts, radii and smooth junctions; the engine computes the surface. The core is a signed distance field (SDF) with smooth unions, and the mesh only appears at the end.

The focus of v1 is parts for 3D printing, driven by an agent over MCP. The full plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md).

## Status: phase 0 (foundation and viewer)

What exists:

- `sphere`, `ellipsoid` and `blend` (smooth union), with a scene, revisions and transactional eval;
- CPU render to a PNG with four views (front, side, three-quarter and top);
- meshing with Surface Nets;
- a live viewer in the browser, with colour by part, a log of every eval and a watch mode.

Not there yet: the MCP server, `sweep`, `carve`, relative anchors and mesh export (phase 1).

## Usage

Needs a recent Rust (tested on 1.99).

```
cargo run --release -p barro-cli -- run examples/two-spheres.barro --viewer --watch
```

Open the address it prints (`http://localhost:7777`) and edit the file: the page updates when you save. `--open` opens the browser for you and `--port` changes the port.

To write only the image:

```
cargo run --release -p barro-cli -- run examples/figure.barro --view figure.png
```

## The language, so far

```
# X to the right, Y up, Z to the front
body   = ellipsoid(at: (0, 0.75, 0), size[0.55, 0.75, 0.5])
head   = sphere(at: (0, 1.85, 0.05), r: 0.42)
figure = blend(body, head, k: 0.25)
```

- Each `name = ...` creates a part. Defining the same name again replaces the definition and recomputes what depends on it.
- The model is the part no other part uses.
- `blend(a, b, ..., k: 0.2)` is the smooth union; `k` is the fillet radius, and `k: 0` gives a hard junction. Without `k`, it is a quarter of the thinnest part.
- `a |> blend(b)` is the same as `blend(a, b)`.
- `size[rx, ry, rz]` are the three radii of the ellipsoid.

## Crates

| Crate | Does |
| --- | --- |
| `barro-sdf` | primitives, `smin` and the stack bytecode that evaluates the field |
| `barro-lang` | parser, AST and the construction of the SDF graph, with its errors |
| `barro-core` | scene, revisions, rollback and the event channel |
| `barro-mesh` | Surface Nets |
| `barro-render` | raymarching on the CPU |
| `barro-viewer` | local, read-only page that listens to the core's events |
| `barro-cli` | the `barro` command |

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

Notes for agents working on this repository are in [AGENTS.md](AGENTS.md).

## License

Apache-2.0. The viewer embeds three.js (MIT), in `crates/barro-viewer/assets/vendor`.
