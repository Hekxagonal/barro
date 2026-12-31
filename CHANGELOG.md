# Changelog

What changed for someone who uses Barro, newest first. The engine is below 1.0: the language and the tools may still change between versions.

## 0.4.0

- **Building on a model made elsewhere.** `mesh("body.glb", height: 1.7)` reads an STL, an OBJ or a GLB into the scene as something to build on: a body to dress, a head to put hair on. It is drawn in grey and is not the model; its anchors and `on:` work as on any part. `up`, `turn` and `at` put it the right way, and `detail` says how fine it is kept.
- **A piece that fits it.** `offset` moves a surface out or in and `keep` cuts a shape by another, so a shirt is a shell around the body, kept where the chest is, with a clearance cut out of it. The group `meshes` of `guide` and the skill have the recipe.
- **A mesh that is worked on is clay.** Inflate, bend or blend a mesh that was read and the result is a part of the model like any other, and is exported.
- **One region in finer cells.** `only: zone` reads just the box around a shape of the scene and spends the cells there: a hand read this way keeps its fingers apart, where the whole body at the same `detail` makes a mitten. The region stays in its place and at the size of the whole mesh.
- **Real size.** `mm: 1700` on a mesh gives `inspect` and `export` their millimetres, with no height to pass.
- **`inspect` measures the fit**: how deep the model goes into the mesh it was built on, or the smallest gap left, and how precise that number is.
- **Views and export.** `view` leaves the meshes out with `mesh: false` (`--no-mesh`), and `export` writes them with the model with `with_mesh: true` (`--with-mesh`).
- **Where a mesh is read from.** Only from a file of this machine: a path of the network or of a device and an address are refused, and so is a file that is not an STL, an OBJ or a GLB, before anything is opened.
- **Changed: a lock laid on a shape.** With `on:`, the width of a `lock` or a band now follows the surface under it, so a lock that leaves a parting sideways and then falls no longer stands on its edge. Scenes with hair laid on a head look different.
- **Viewer.** A mesh that was read is drawn in both modes; its samples are sent to the page once and kept, not with every eval.

Known limits: a scene reads up to four meshes; a wall thinner than the cell of a mesh is lost, so small features want `only`; the anchors of a region are those of the piece that was cut, so take anchors from the whole mesh; the Mesh mode of the viewer shows pinholes in a wall of a few millimetres that the exact view and the export do not have; a drive letter that stands for a folder of the network is not told apart from a disk.

## 0.3.0

- **Coils and waves.** A `sweep` winds around its own line with `turns` and `amplitude`: a curly tail, a spring, a spiral horn. With `flat` it is a wave in one plane; `towards` and `phase` say on which side and where it starts.
- **Locks.** `lock` is strands side by side on one line, as one part, that waves, coils as a ringlet, narrows to a tip and turns over with `twist`: a lock of hair, a tassel, a braid.
- **Bands.** A `sweep` with `width` is one flat body with round edges: a ribbon, a strap, a leaf, a fin.
- **A line laid on a shape.** `on: head` moves a `sweep` or a `lock` out to the surface of a shape wherever it would be inside it, and `lift` says how far out it stays: hair on a head, a strap, a seam.
- **Copies.** `copies` repeats a `sweep` or a `lock` about an axis (`around`, `axis`, `spread`), and `vary` with `seed` makes each copy its own: a head of hair, a mane, petals, the legs of a spider.
- **`guide`** has three new groups for these: `coils`, `locks` and `copies`. The skill has a recipe for hair with a fringe.
- **Command line.** `--each-part` exports every part of a scene in one run, `--part NAME --in-place` keeps a part where it is and at the scale of the whole model, and `--cell MM` gives the resolution as a cell size in millimetres.
- **Changed: the scale of an export.** The scale of a piece now comes from the true size of the surface, so `inspect` and the export agree on `mm_per_unit` at any resolution. The mesh is no longer stretched to the height asked for: one that lost a thin tip to the grid is that much shorter.
- **Fixed.** Thinning a mesh with `--triangles` no longer leaves needles along a tube or triangles without area. An export says when its mesh is in loose pieces, and `inspect` gives the true distance of a loose piece, no longer takes a fragment of its own mesh for a part that is apart, and is several times faster on models in loose pieces.
- **Viewer.** The mesh of a revision shows as soon as it is built, before its measures. The exact view skips what is too far from a ray, as the engine does, so a head of hair no longer hangs the GPU.

Known limits of the new shapes: copies turn about one axis only; with an even number of copies in a fan none is on the line as written; the exact view shows the flat triangles of a band that turns over sharply.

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
