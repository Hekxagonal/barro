# Changelog

What changed for someone who uses Barro, newest first. The engine is below 1.0: the language and the tools may still change between versions.

## 0.2.0

- **Modelling from a picture.** `reference` takes a sheet with views of the subject (front, side, back) and cuts out its figures; `view` with `mode: "match"` lays the outline of the model over them and shows where it is off. `barro reference` and `barro run --reference` do the same on the command line, and `--turnaround` draws such a sheet of a model.
- **New sculpting.** `layer` raises a band or a plate with a flat top, or sinks a panel: a shell, a belt, a cuff. `grab` pulls a region of the joined model, a muzzle out or a belly down. `within: part` keeps a brush or `noise` inside one part of a joined model.
- **`guide`, a new MCP tool.** The description of `eval` now carries only the core of the language, and `guide` gives the reference of one group of operations when the agent needs it: `junctions`, `deformations`, `brushes` or `relief`. The texts no longer run into the 4096 characters a client keeps.
- **Print checks.** `inspect` names the parts that need supports, reports slender parts that stand alone on the bed and finds small feet in a fine slice; every part of its report has its `center` beside its `size`. A scene that says `target display` is not asked about printing.
- **Viewer.** While the camera moves the mesh stands in for the exact surface, and the exact picture is drawn in bands, so turning a heavy model stays smooth.
- **Skill.** A section on modelling from a picture, with the request for an image model, and recipes for a shell with plates and for a mass pulled in place.

## 0.1.0

The first release.

- **The engine.** Organic shapes from named parts joined smoothly: `sphere`, `ellipsoid`, `capsule` and `sweep`; `blend` with a fillet that can be local, vary from point to point or stay inside the shapes; `carve`, `mirror_x`, `flat_base`, `hollow`; parts placed by the anchors of other parts, on their box or on their surface.
- **Sculpting.** `bend`, `twist` and `taper`; the brushes `inflate`, `pinch`, `crease` and `flatten`, as dabs, straight strokes or curves; `noise`.
- **For an agent, over MCP.** `eval`, `view` (four views in one image, a close-up of one part, silhouette, parts and curvature), `inspect` (size, loose pieces, wall thickness, overhangs, balance), `history` and `export` to STL, 3MF, GLB and OBJ in millimetres. With the viewer, `grade` asks a person to grade models side by side.
- **Live viewer.** A local page that draws the model itself on the GPU, with the mesh as a fallback, a timeline of revisions and a log of every eval.
- **Command line.** `barro run` with `--view`, `--export`, `--inspect`, `--viewer` and `--watch`; `barro spec` prints the language.
- **A skill** with the workflow, recipes and proportion tables for cartoon figures.
- **Install.** Prebuilt binaries for Windows x64, Linux x64 and macOS (arm64 and x64) in the GitHub release, and the npm package `barro-mcp`, which downloads the one for the machine: `npx -y barro-mcp`.

Known limits: one solid shape, without colour, texture or rig; no rotation of parts; no cut planes; a figure modelled by an agent has not been recorded as printed yet.
