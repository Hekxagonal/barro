# Barro

A headless Rust engine that models organic shapes from structure and intent, not from vertices. Whoever models describes parts, radii and smooth junctions; the engine computes the surface. The core is a signed distance field (SDF) with smooth unions, and the mesh only appears at the end.

The focus of v1 is parts for 3D printing, driven by an agent over MCP. The full plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md); what is done, what is open and what the evaluation has shown is in [docs/status.md](docs/status.md).

Barro was inspired by [Sculta](https://github.com/wrong-nebula/sculta), a Rust modelling engine for AI agents that is made for exact parts and assemblies. Barro takes the other side, organic shapes, and shares no code with it. The two work together through files: in [demo/barro-sculta](demo/barro-sculta/README.md), Barro models an elephant head and Sculta makes the wall plate that holds it.

<a href="https://claudebuildersbrasil.com/selo/63879c31c785"><img src="https://claudebuildersbrasil.com/api/publico/selos/63879c31c785/pequeno-en@2x.png" alt="Barro is a Claude Builders Brasil community project" width="656"></a>

## Install

Prebuilt binaries for Windows x64, Linux x64 and macOS (arm64 and x64) come with every [release](https://github.com/Hekxagonal/barro/releases). The npm package `barro-mcp` downloads the one for your machine the first time it runs, so with Node 18 or newer nothing else is needed:

```
claude mcp add barro -- npx -y barro-mcp --viewer
npx -y -p barro-mcp barro run scene.barro --view out.png
```

The first line registers the MCP server in Claude Code; any client that starts a stdio server uses the same command, `npx -y barro-mcp`. The second runs the command line. Without Node, download `barro` and `barro-mcp` from the release, or build them: `cargo install --git https://github.com/Hekxagonal/barro barro-mcp barro-cli`.

What changed in each version is in [CHANGELOG.md](CHANGELOG.md).

## Status: version 0.4.0

What exists:

- the language: `sphere`, `ellipsoid`, `box` (with round edges), `capsule`, `sweep` (a tube on a curve, or wound around it with `turns` and `amplitude`, as a coil or as a flat wave), `lock` (strands side by side on one line), a flat band (a `sweep` with `width`), `copies` of either about an axis, each a little different, `blend` (smooth everywhere, in one place only, with its own fillet at each point, or turned inward as a groove), `carve`, `mirror_x`, `flat_base`, `hollow`, the deformations `bend`, `twist` and `taper`, `grab` to pull a region, the brushes `inflate`, `pinch`, `crease`, `layer` and `flatten`, `noise` for surface relief, `mesh` to read a model made elsewhere (STL, OBJ or GLB) as something to build on, with `offset` and `keep` for a piece that fits it and `only` to read one region of it in finer cells, and anchors relative to other parts (`torso.top`, `head.local(0.4, 0.2, 0.9)`), with a scene, revisions and transactional eval;
- an MCP server with seven tools: `eval`, `view`, `inspect`, `history`, `export`, `reference` and `guide`, which gives the agent the part of the language reference on one group of operations when it needs it;
- print checks: loose pieces, thin walls, parts that would print in mid-air, overhangs and the parts that need supports (off for a scene that says `target display`), contact with the bed and balance;
- export to STL, 3MF, GLB and OBJ, scaled to a height in millimetres, thinned to a triangle budget where the surface is flat;
- CPU render to a PNG with four views (front, side, three-quarter and top), as lit clay, silhouette, colour by part or curvature;
- meshing with Surface Nets over a pruned grid, with Dual Contouring vertices in the exported mesh so that creases stay sharp;
- a live viewer in the browser that draws the model itself on the GPU (raymarching in WGSL, with the mesh as the fallback and for the wireframe), with the same view modes, the checks of the model, a timeline of revisions with side by side comparison, a log of every eval and a watch mode;
- a grading page in that viewer: the agent puts several models side by side, a person grades them, and the grades go back to the agent;
- a skill with the modelling workflow and proportion tables, and an agent evaluation.

These three were modelled by Claude Sonnet 5.6 (the dragon and the octopus) and Claude Opus 5.6 (the wizard) through the MCP tools, the wizard and the octopus from a request as short as "an octopus, 60 mm tall" and the dragon from a sentence, and are shown as the agent left them:

![A sitting dragon with its wings half open, a wizard with a hat and a staff and an octopus, in clay](docs/img/cartoons.png)

The scenes are [dragon](examples/dragon.barro), [wizard](examples/wizard.barro) and [octopus](examples/octopus.barro); [examples/](examples) also has a mud monster, a turtle and a mouse from the same list of requests, a [gift box](examples/gift.barro) made of the one shape with flat faces, and four scenes modelled from a sheet of pictures (a [wizard](examples/wizard-from-picture.barro), a bear cub, a puppy and two dragons), and the [project page](https://hekxagonal.github.io/barro/) shows every one of them in 3D beside its code. The agent models a cartoon unless it is asked for something realistic.

Not there yet: cut planes and sections, a grammar file for constrained generation, rotation of parts, a uniform remesh, the `.sdf` grid format and release 1.0. The full list is in [docs/status.md](docs/status.md).

### Sculpting

Shapes give the masses; sculpting changes a shape that already exists:

```
tail0 = sweep(from: body.start, dir: back, len: 1.6, radius[0.25, 0.16, 0.06])
tail  = bend(tail0, angle: 120, towards: up)                                  # curl it; what sits on tail.end follows
snout = taper(head, to: 0.6, axis: front)                                     # narrow towards the front
cheek = inflate(snout, at: snout.local(0.8, -0.2, 0.3), r: 0.25, by: 0.07)    # a soft bump
mouth = crease(cheek, from: snout.local(-0.5, -0.3, 0.9), to: snout.local(0.5, -0.3, 0.9), r: 0.06, by: 0.02)
skin  = noise(mouth, scale: 0.08, amp: 0.008)                                 # fine relief all over
```

`bend`, `twist` and `taper` deform a part along its centre line. The brushes `inflate`, `pinch`, `crease`, `layer` and `flatten` work at a point (`at:`) and, all but `flatten`, along a stroke laid on the surface, straight (`from:`, `to:`) or curved (`spline[...]`), with a reach `r` and a depth `by`; a stroke fades out at its ends, and `both_sides` repeats a brush on the other side. `noise` adds relief. `grab` pulls what is near a point along a direction, and `within: part` keeps a brush or a relief inside one part of a joined model. A brush deeper than 0.4 of its reach is widened, and the answer says so.

### Junctions

`k` is how soft a junction is. With `at` and `r` it is soft near one point and dry elsewhere, so a limb that lies along the body keeps its outline. With a list, one side can flow while the other folds, like a drop running down a wall:

```
blend(body, head, k: 0.1)                                     # soft wherever the two are close
blend(body, mirror_x(arm), k: 0.07, at: arm.start, r: 0.2)    # soft at the shoulders, on both sides
blend(wall, drop, k[(drop.top, 0.8), (drop.bottom, 0.05)])    # its own fillet at each point, even in between
blend(head, body, k: 0.2, inward)                             # the curve goes into the parts: a groove between them
blend(head, eye, k: 0)                                        # a hard junction
```

A fillet too wide for its parts swells them into one mass; the answer says so when `k` passes four times the radius of the thinnest one. An `inward` curve too large cuts them apart, and the answer says that too.

### Live viewer

The page draws the model in one of two ways, picked by "Surface" in the toolbar:

- **Exact**, where the browser has WebGPU: the engine sends the program of the distance field (a few kilobytes) and a WGSL shader walks one ray per pixel through it. The true surface is on screen as soon as the eval ends. While you turn, move or zoom the model, the mesh takes its place, and the exact surface comes back when the camera stops.
- **Mesh**: the triangles, sent a moment later. It is what a browser without WebGPU shows, and what the wireframe and the side by side comparison use. A model with walls that are thin for its size gets a finer mesh, and when its walls are too thin even for that, the page says that the mesh is coarser than the model.

The shader takes a few seconds to compile when the page first loads; the mesh shows until then.

### Grading page

`/grade` on the viewer shows the models an agent put up with the `grade` tool, all on one page, each with the grades the agent asked for. Models the agent gave the same `group` share a row under that heading, so that versions of the same thing stay together: buttons from 1 to 5 with a half step, a note for each model and one for the whole sheet. Turning one model turns all of them (each around its own centre and at its own size), with the same view modes and the same choice between Exact and Mesh. A model built on a mesh that was read, such as a shirt on a body, is drawn with that mesh in grey; "Reference mesh" leaves it out, which changes what is seen and not what is graded. Only the models on screen are drawn, so a long sheet stays light. "Send to the agent" gives every grade at once to the agent that is waiting; they can be changed and sent again. What was filled in survives a reload of the page. It is the only thing a page sends back: the scene stays read-only.

## With an agent (MCP)

Register the server in your MCP client as a stdio server, as in [Install](#install), or from a build of your own:

```
cargo build --release -p barro-mcp
claude mcp add barro -- /path/to/barro/target/release/barro-mcp --viewer
```

The server carries the language reference in its instructions and in the description of `eval`, so the agent needs nothing else. Ask for a shape and a height.

- `eval` runs a script on the scene. Errors say the line, the part and how to fix, and change nothing.
- `view` returns one image with the four views; `focus` draws them close around one part, in place on the model, to check a small feature; `mode` picks `silhouette`, `parts` or `curvature` instead of the lit surface.
- `inspect` measures the model and lists what to fix before printing.
- `history` lists the revisions, compares two of them with an image, and goes back to one.
- `export` writes the mesh and reports its size in millimetres, whether it is watertight and whether it came out in more than one piece; `each_part` writes each shape of the scene as an object of its own, in place, `part` with `in_place` one of them, and `cell_mm` gives the detail as the side of a cell.
- `reference` takes pictures of what the model should be: a sheet of 3D renders of one object from the front, a side and the back, on a plain background, as a PNG or JPEG file on the machine of the server. Called with the file alone it shows the figures it found and the check the agent has to make; called again with `checked: true` and the view of each figure it sets them and returns their proportions. With three or four views set, `view` with `mode: "match"` lays the outline of the model over each one and lists where they differ, by height and by part.
- `grade`, only with `--viewer`, asks the person to grade models: it takes up to 48 models (a name, an optional `group` and a `.barro` file, whose meshes are read from its folder, or a script, whose meshes are read from the output folder) and up to 8 grades (a name and an optional description), puts them on the [grading page](#grading-page) and returns its address; called again without models it waits for the answer and returns the grades, the notes and the comment.

### Requirements

Barro is made for agents that have access to the computer where the server runs. Without that access the agent still models and sees the views, but cannot hand over the mesh: the person has to open the folder that `export` reports.

### Skill

[skills/barro/SKILL.md](skills/barro/SKILL.md) holds the workflow (main masses, silhouette, junctions, detail, print checks) and recipes and proportion tables for cartoon figures, and for a realistic human when asked. Its section "From a picture" says how to model from a turnaround sheet with `reference`, and what to ask an image model for when the person has no such sheet. For Claude Code, copy the folder to `~/.claude/skills/barro`. The npm package and every release carry the same file.

Exported files and the current scene (`scene.barro`) go to a new folder in the temp directory, or to `--out-dir <DIR>`. `--viewer` also opens the live page on `http://localhost:7777` (`--port` changes it); the page is only served to the same machine.

## From the command line

With the binary installed the command is `barro`; from the repository it needs a recent Rust (tested on 1.99):

```
cargo run --release -p barro-cli -- run examples/two-spheres.barro --viewer --watch
```

Open the address it prints (`http://localhost:7777`) and edit the file: the page updates when you save. `--open` opens the browser for you and `--port` changes the port.

`barro spec` prints the language reference and `barro eval-report <FOLDER>` the numbers of an evaluation round.

To write the image and a mesh ready for a slicer:

```
cargo run --release -p barro-cli -- run examples/fish.barro --view fish.png --export fish.3mf --height 60
```

The extension picks the format. STL and 3MF are in millimetres with Z up and the piece sitting on the bed; OBJ is in millimetres and GLB in metres, both with Y up. `--part <NAME>` shows and exports a single part, `--focus <NAME>` draws the views close around a part of the whole model, `--mode silhouette` (or `parts`, `curvature`) changes what the image shows, `--inspect` prints the measures and the print checks as JSON, and `--triangles <COUNT>` sets the most triangles in the file (100000 by default, 0 keeps them all). `--cell <MM>` gives the side of a grid cell in millimetres instead of `--resolution`, a count of cells along the longest side: the same detail for a piece of any size. What a grid costs follows the surface of the piece and not the box around it, so a long thin piece, such as a lock of hair, can have up to 16384 cells along its length; a cell too small for the surface of the piece is refused, with the smallest cell that it can have. A scene with several shapes that are not joined, or one printed in pieces, is written with `--each-part`: each shape is meshed on a grid of its own and goes where it is in the model, at the scale of the whole model, as one named object for each in a GLB, an OBJ or a 3MF, and as one file for each (`name-part.stl`) in STL. `--part <NAME> --in-place` does the same for one part of any scene; without `--in-place` a part is exported alone, as tall as `--height`. The scale is the height asked for over the true height of the surface, whatever the resolution: the export prints it and `--inspect` gives the same number as `mm_per_unit`, so a point of the model is at that many times its coordinates, in millimetres, in an OBJ (and in metres, a thousandth of it, in a GLB). The mesh is made to print and to look at: thinning keeps triangles even where the surface curves and long where it is flat, and nothing lays them out for bending with bones.

To compare a model with a picture of what it should be, a sheet of 3D renders of one object from the front, a side and the back on a plain background:

```
cargo run --release -p barro-cli -- reference sheet.png --out figures.png
cargo run --release -p barro-cli -- run scene.barro --reference sheet.png=front,right,back --view match.png --mode match
```

The first command shows the figures it found, numbered; with `--views front,right,back` it prints their proportions instead. The second lays the outline of the model over each view (grey where they agree, red where the model lacks clay, blue where it has too much) and lists where they differ most, by height and by part. `right` is the view where the figure faces the left of the picture. `--turnaround sheet.png` draws such a sheet of the model itself. The MCP server does the same with `reference` and `view`.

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
- Parts are placed relative to each other, not by computed coordinates: `head.top`, `tail.end`, `head.local(u, v, w)` inside its box, `head.surface(u, v, w)` on its surface.
- X is to the right, Y is up and Z is to the front. Units are relative; the real size is given at export.

The full reference is short: [crates/barro-lang/spec.md](crates/barro-lang/spec.md), also printed by `barro spec`. What each parameter means (`k`, `at`, `r`, `by` and the others), with its defaults and limits, is in [docs/language.md](docs/language.md).

## Crates

| Crate | Does |
| --- | --- |
| `barro-sdf` | primitives, `smin`, deformations, brushes, noise and the stack bytecode that evaluates the field |
| `barro-lang` | parser, AST and the construction of the SDF graph, with its errors |
| `barro-core` | scene, revisions, rollback and the event channel |
| `barro-mesh` | Surface Nets, Dual Contouring vertices, decimation and the export to STL, 3MF, GLB and OBJ |
| `barro-render` | raymarching on the CPU |
| `barro-inspect` | measures and print checks, read from the field and a mesh of it |
| `barro-viewer` | local page that listens to the core's events and draws the field on the GPU, read-only but for the grades of the grading page |
| `barro-cli` | the `barro` command |
| `barro-mcp` | the MCP server, over stdio |

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

### Releasing

A tag `v<version>` on `main` runs `.github/workflows/release.yml`: it builds `barro` and `barro-mcp` for the four targets, puts them in a GitHub release with their checksums and the skill, and then, in a job of its own that can be run again alone, publishes `npm/` as `barro-mcp` with those checksums inside. The tag, `version` in `Cargo.toml` and `version` in `npm/package.json` must be the same, and `CHANGELOG.md` needs a section for it: that section is the text of the release. Started by hand, the workflow builds and asks npm whether it trusts it (`npm-trust`, the job that shows a wrong setting before the release does), and publishes nothing. Publishing to npm uses no token: the package `barro-mcp` on npmjs.com has this repository and the file `release.yml` as its trusted publisher, with `npm publish` allowed, so renaming the workflow or moving the repository means setting that again. GitHub cancels a job that waited fifteen minutes for a machine, which the macOS ones often do: the job `again` then asks `.github/workflows/rerun.yml` to start the cancelled jobs again when the run has ended, three times at most, and a build that failed is left for a person.

What the tests cover, by crate:

| Crate | Tests check |
| --- | --- |
| `barro-sdf` | distances of every primitive and operation, bounds, that `eval_near` agrees with `eval` near the surface, that a ray step never crosses a deformed surface, the bytecode layout |
| `barro-lang` | parsing, anchors, every error message with its suggestion, and that every example of the spec builds and changes its shape |
| `barro-core` | revisions, rollback, events |
| `barro-mesh` | closed meshes on real scenes, sharp vertices, decimation (closed, volume kept, on the surface), the export formats and the triangle budget |
| `barro-render` | views, modes, silhouettes |
| `barro-inspect` | pieces, walls, overhangs, balance |
| `barro-viewer` | the event stream and the frames over a real WebSocket, old revisions over HTTP, a grading sheet from the models to the grades sent back, and that the WGSL shader is valid |
| `barro-mcp` | the tools over stdio against the real binary, `grade` with the viewer and a page that answers |

Notes for agents working on this repository are in [AGENTS.md](AGENTS.md).

### Agent evaluation

[eval/requests.txt](eval/requests.txt) is a fixed list of things to model. [eval/requests-cartoon-2.txt](eval/requests-cartoon-2.txt) is the short cartoon test in use now (`--requests`); [eval/requests-cartoon.txt](eval/requests-cartoon.txt) is the one before it. `eval/run.py` runs each one in a fresh headless Claude Code session that has only the Barro tools and none of the settings, instruction files or memories of the machine, and `barro eval-report` reads the logs the server leaves (`session.jsonl`): how many scripts ran without error, how many evals a model took, how often it looked at the model, whether it was exported, and the tokens written and the cost. [eval/requests-reference.txt](eval/requests-reference.txt) is the test of modelling from a picture: each line has its turnaround sheet in `eval/references/`, which the session finds in its folder, and the report also says what the agent did with it. Every session is a paid model run.

```
cargo build --release -p barro-mcp -p barro-cli
python eval/run.py --out eval-runs/first --model sonnet --skill --only 1-5
```

`--skill` gives the sessions the skill as extra instructions, `--model opus` changes who models, `--bin <FOLDER>` runs another build of the engine, and `--dry-run` shows the commands without spending anything. Each request gets a folder with the scene, the exported file, the server's log and a picture of the four views, to grade shape side by side between rounds. `eval-runs/` is not versioned: the rounds run so far and what they showed are written down in [docs/status.md](docs/status.md).

The counts say how the agent worked, not how good the shape is. For that a person grades the rounds without knowing which is which:

```
python eval/grade.py page --out eval-runs/grades-1 --requests eval/requests-cartoon-2.txt eval-runs/<round> eval-runs/<round>
python eval/grade.py score eval-runs/grades-1
```

The first command opens the [grading page](#grading-page) on `http://localhost:7781/grade` with every request on it, a row for each: its models in 3D, side by side under letters, in an order that changes with the request. "Send to the agent", once every grade is given, writes `grades.md`; the page keeps what was filled in if it is reloaded. The second one gives the mean of each round. What each grade means is in [eval/rubric.md](eval/rubric.md).

`python eval/grade.py sheet` draws the same comparison as pictures instead, with a `grades.md` to fill in by hand: that is what a model session grades.

#### Rounds compared

The test in use now is five short requests in a cartoon style: a mouse, a rabbit, a fish, a mushroom and an open hand. Two rounds of it, each with two models, one session per request. Every session exported its model. The hand joined in round 2.

| Round | Model | Engine | Scripts without error | Evals per session | USD per session |
| --- | --- | --- | --- | --- | --- |
| `cartoon-sonnet` | Sonnet | round 1 (`e05f850`) | 8 of 8 | 2.0 | 0.07 |
| `spot-sonnet` | Sonnet | round 2 (`49e4af5`) | 9 of 11 | 2.2 | 0.07 |
| `cartoon-opus` | Opus | round 1 (`e05f850`) | 13 of 13 | 3.2 | 0.18 |
| `spot-opus` | Opus | round 2 (`49e4af5`) | 20 of 20 | 4.0 | 0.21 |

Round 2 has a smoother junction, a junction that can be soft in one place only (`at:` and `r:`), fairer shading in the pictures and a better skill. Grades from 1 to 5, given blind by a separate Claude session with [eval/rubric.md](eval/rubric.md), mean of the four requests both rounds have:

| Model | Shape, round 1 | Shape, round 2 | Finish, round 1 | Finish, round 2 |
| --- | --- | --- | --- | --- |
| Sonnet | 3.6 | 3.5 | 3.5 | 3.4 |
| Opus | 4.1 | 4.3 | 3.5 | 3.6 |

- **The defects that started round 2 are gone from the pictures:** the dark outline around the ears, and arms that melted into the body for their whole length. Both models used the new junction on the arms of the mouse and the rabbit.
- **The mean grade did not move.** The differences are within the noise of one session per request. A person graded round 1 but not round 2.
- **A figure passes with 4 or more in shape and in finish.** In round 2 the mouse, the rabbit and the mushroom of Opus pass; none of Sonnet's do. The fish is still the weakest: the gill runs into the side fin.
- **The model weighs more than the engine.** Opus sends about twice as many scripts as Sonnet, adds more detail and costs about three times as much.

<details>
<summary>Round 1 and round 2, with the same model</summary>

![Four requests in the first and in the second cartoon round, with Sonnet and with Opus](docs/img/eval-engines.png)

</details>

<details>
<summary>Sonnet and Opus, on the same engine</summary>

![The five requests of round 2, modelled by Sonnet and by Opus](docs/img/eval-models.png)

</details>

The earlier rounds, which compared phase 2 and phase 3 of the engine on other requests, are in [docs/status.md](docs/status.md).

`python eval/compare.py` draws both sheets again from the folders in `eval-runs/`, without running any session (it needs Pillow and the release build of `barro`).

A change to the language is kept only if these numbers do not get worse. Compare rounds of the same model: the model that drives changes the result more than the engine does.

### Project page

`page/` builds a page with the examples in 3D and the evolution of the engine. `python3 page/update.py` (needs Pillow) writes it to `page/dist`, and a push to `main` that changes `page/` publishes it on GitHub Pages. The models, measures and test counts come from the commit named in `source`, in `page/content.json`: newer work shows up only when that line changes. The text is in the same file and in `page/template.html`, and the script warns when a phase moved in `docs/status.md` and that text needs a review.

The page also has a critter maker for people who do not program: `page/critter.js` turns a few choices into a Barro script and an STL file, in the browser. After a change to the joins, the primitives or the curve of `sweep`, run `node page/critter_test.mjs target/release/barro`, which compares the critters with the engine.

## License

Apache-2.0. The viewer embeds three.js (MIT), in `crates/barro-viewer/assets/vendor`.
