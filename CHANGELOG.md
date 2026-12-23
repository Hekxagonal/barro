# Changelog

What changed for someone who uses Barro, newest first. The engine is below 1.0: the language and the tools may still change between versions.

## Unreleased

- **Modelling from a picture.** The tool `reference` takes a sheet of 3D renders of one object from the front, a side and the back (PNG or JPEG), cuts it into its views and gives their proportions; `view` with `mode: "match"` lays the outline of the model over each view and lists where they differ, by height and by part. On the command line: `barro reference`, `barro run --reference ... --mode match` and `--turnaround`, which draws such a sheet of a model.
- **The skill** has a section on working from a picture and on what to ask an image model for.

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
