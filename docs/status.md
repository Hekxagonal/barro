# Status

Where the work stands against the plan in [planejamento.md](planejamento.md) and what is still open. What the evaluation rounds showed is in [evaluation-log.md](evaluation-log.md); every other document is in the [index](README.md). Last updated on 2026-12-23; update it when a phase moves or an open item closes.

## Phases

| Phase | State |
| --- | --- |
| 0 · Foundation and viewer | done |
| 1 · MVP | done |
| 2 · Feedback and quality | built; one exit criterion not checked (see below) |
| 3 · Sculpting | built; the speed criterion is met, the shape criterion is not, on the five requests graded |
| 4 · Distribution | first release out as 0.1.0, not 1.0 |

## Open items

### Exit criteria

- **Phase 2, a real print.** The plan asks for a figure modelled by the agent and printed without repair. Nobody has recorded doing it.
- **Phase 3, shape score.** The plan asks for the human shape grade to rise 0.5 point over the 20 requests. On the five requests run so far Sonnet is at 2.3 on both engines and Opus went from 3.9 to 3.4, but phase 3 ran with a good part of the language missing (see [The cut instructions](evaluation-log.md#the-cut-instructions)). With all of it delivered the grades are the same: 2.4 and 3.4. Nothing so far suggests the criterion would be met on the whole list. Either accept phase 3 on what it does deliver, or work on making the agent refine more before grading again. This is a decision for the owner of the project.
- **Phase 3, speed.** Met: the hand with five fingers renders in about 1 s in a release build (the limit is 2 s).

### Left out of phase 3

- **Uniform remesh.** Decimation already puts triangles where the surface curves; no case has asked for more.
- **Adaptive octree in Dual Contouring.** Sampling is pruned by blocks, and the exported mesh has Dual Contouring vertices, but on a regular grid.
- **`.sdf` grid format.** Nothing reads it today.
- **A BVH for the GPU raymarcher.** The shader runs every instruction for every pixel; only sweeps are skipped by their box. Fine for the models so far, a cost that grows with the number of parts.
- **`skeleton` primitive.** Out of v1 by decision: the evaluation did not show agents failing to connect limbs.

### Left out of phase 2

- **`meshopt` compression of the frames** sent to the viewer.
- **Remeshing only the blocks that changed.** The viewer meshes the whole model again on every revision. With the GPU view the mesh matters less than it did.

### Phase 4

Started on 2026-12-22, with three decisions of the owner that depart from the plan:

- **Native binaries, not WASM.** The server uses threads, sockets and the viewer, which a WASM build would lose or need rewritten. A tag builds `barro` and `barro-mcp` for Windows x64, Linux x64 and macOS (arm64 and x64) and publishes them in a GitHub release; the npm package `barro-mcp` (`npm/`) is a launcher that downloads the binary of the machine, checks it against the checksum it carries and runs it, so `npx -y barro-mcp` still works without installing anything. Linux arm64 has no binary. `planejamento.md` was not changed.
- **The first release is 0.1.0.** 1.0 waits for the exit criteria still open above (a real print, the shape criterion of phase 3).
- **`barro-mcp` is the name on npm**; `barro` was taken there. Nothing is published to crates.io: `cargo install --git` works without it.

Checked on Windows against a local stand-in for the release: download, checksum, a tampered binary refused with nothing installed, the command line exporting a model and the server answering `initialize` through the launcher, with nothing but the protocol on standard output.

Still open:

- A release published without a token: the workflow no longer reads `NPM_TOKEN` and counts on the trusted publisher that the owner sets for `barro-mcp` on npmjs.com (repository `Hekxagonal/barro`, workflow `release.yml`, `npm publish` allowed). It is only proved by the next release.
- The macOS and Linux binaries were never run by a person; the workflow runs each one on its runner except the macOS x64 one, which is cross-built.
- Release 1.0.

Version 0.1.0 went out on 2026-12-22: the tag `v0.1.0`, the GitHub release with the eight binaries, and `barro-mcp@0.1.0` on npm. Checked from an empty folder with `npx`: the command line exported the turtle watertight and the server answered `initialize`. Two things to know for the next one: the macOS runners were short that day and their jobs were cancelled before starting, twice, so the cancelled jobs were run again (`gh run rerun <id> --failed`); and npm refuses a token that does not have "bypass 2FA", after which only the `npm` job is run again. npm keeps a placeholder version `0.0.0-stage` beside 0.1.0; `latest` is 0.1.0.

### The grading page

Asked for by the person on 2026-12-18, outside the phases of the plan: a way for an agent to show several models and get grades back.

- The MCP tool `grade` takes up to 48 models (a name, an optional group and a `.barro` file or a script) and up to 8 grades (a name and an optional description), builds each model in an engine of its own and puts them on the page `/grade` of the viewer. Called without models, it waits for the person and returns the grades, the notes and the comment, as lines and as JSON. The tool is only offered when the server runs with `--viewer`, so the evaluation sessions, which run without it, do not see it.
- The page draws the models side by side, Exact or Mesh, in the four view modes, and turns them together. Grades go from 1 to 5 in steps of 0.5; one left out comes back as not graded.
- With this the viewer is no longer strictly read-only, as the plan says: a page can send grades. They go to whoever put the models up (`Viewer::answer`), never to the core, and the request is refused from another origin. `planejamento.md` was not changed.
- Checked in a browser with WebGPU on the wizard, the octopus and the turtle, through the real binary over stdio: both surfaces, clay, parts and silhouette, turning together, grades with a half, a note, and the answer arriving at the client.
- From 2026-12-18 the person grades the rounds on this page: `python eval/grade.py page` drives the server over stdio, puts every request on one sheet, a row for each with its models under shuffled letters, and writes the `grades.md` that `score` reads when the person sends with every grade given. For that, also on 2026-12-18, a model got a `group`: models of one group share a row under its heading, a name only has to be new within its group, the limit went from 12 to 48 models, and the page draws only the models on screen. A model session still grades the pictures of `sheet`.
- Not done: the tool itself does not shuffle or hide names (the script does it), and `barro` itself has no command that opens the page.

### Modelling from a picture

Built, with one round run, and on `main` since 2026-12-23; it comes after 0.1.0, so no release has it yet. The plan is in [reference-image-plan.md](reference-image-plan.md), the trial and the round in [evaluation-log.md](evaluation-log.md#modelling-from-a-picture).

- **Built (step 1 of "Order of work"):** `barro-render/src/outline.rs` cuts a sheet into its figures, reads their proportions, finds where the outlines agree most with the model, lists the bands that differ with the part to name, and draws the three images; `View::Back` and `View::Left`; `Program::leading_part`; in the CLI `barro reference <picture>` (the look, and the set with `--views`), `barro run --reference sheet.png=front,right,back --view out.png --mode match` and `barro run --turnaround sheet.png`. The eleven tests of the plan pass, with two more.
- **Built (step 2):** the tool `reference` of the MCP server (look, set, what is set, clear), `mode: "match"` of `view`, one sentence in `INTRO`, and a test over stdio. The server reads a picture from any path on its machine, as `grade` reads scenes, PNG or JPEG up to 20 MB: the choice the plan left open, taken on 2026-12-23 because it is the rule that already exists; `--reference-dir` was not added. The picture of the look is sent at 1024 pixels at most.
- **Built (step 3):** the section "From a picture" of `skills/barro/SKILL.md`, written on 2026-12-23 after the owner saw the trial and said to go on: the check, the set, the first masses from the numbers, `match` and when to stop, with the request for an image model, what to keep in it and what to adapt. Its numbers (0.99 for a model against its own sheet, 0.6 to 0.7 for another figure of the same kind) are the ones of the trial.
- **Built (step 4):** `eval/requests-reference.txt` with the five sheets of the trial in `eval/references/` (the wizard, 5, is optional) and, added later the same day, the sitting dragon (6); `eval/run.py` reads `request | picture=views`, copies the picture into the folder of the session, tells the agent its name and not its views, allows `reference`, and leaves `match.png` and `match.txt` of the final model; `barro eval-report` counts sets, whether the views were named as listed, the calls of `match` and the overlap of the model left. Not done from the plan: the list has no sheet that should not pass, the words-only pair has no list of its own, and the grading page does not show the reference next to the models.
- **Different from the plan:** a picture is read at 2048 pixels on its longer side, not 1024, so that a model against its own turnaround reaches 0.99; a large shape is always a figure of its own and only small shapes are grouped by column, because on a real sheet the tail of one figure reached under the wing of the next; the coarse search is followed by a finer one on the full images; the look and the set have a command of their own, `barro reference`, since they need no scene.

Still open:

- `match` compares outlines only. What differs from the picture is now the detail inside the outline (faces, folds, buckles), and the owner named that as the next gain.
- The gain from a picture is not measured: there is no round of the same requests in words only.
- Not tried: a sheet that should not pass the check, a sheet made from a picture of the user's, a kept pose, an object.

### Evaluation

- Proposed and not done: a sheet that shows two pictures of one request and asks which is better, which separates good figures better than a grade.
- The scale from 1 to 5 may need adjusting, the figures of the 5.6 models being much more detailed than the ones it was written for.
- `k[...]` and `inward` were hardly used in the round that was meant to measure them, so what they are worth is not known.

### Smaller things noticed on the way

- The viewer's shader takes a few seconds to compile on the first load of the page; the mesh shows until then.
- In the exact view the floor grid is always drawn behind the model, also when the camera looks from below.
- No rotation of parts; an operation for it is not in any phase.
- Sonnet stops after about two evals even with the skill asking for rounds of detail, and then lists defects it could have fixed. The instructions, the skill and the first clean `inspect` now ask for a review of the shape before export, `export` warns when nobody looked at the revision in the file, and the skill has recipes for fingers, hind legs and faces. The first rounds with it (`review-sonnet`, `review-opus`) iterate and sculpt more. The grades do not show a better shape for Sonnet, and for Opus the gain is within the noise.

## Checks at the last update

`cargo test --workspace` (164 tests), `cargo clippy --workspace --all-targets` and `cargo fmt --all --check` pass. The viewer was last checked whole in a browser with WebGPU at `d70b632`: exact and mesh surfaces, the four view modes, orbit, wireframe and live update on save; the grading page on 2026-12-18. On the changes that made strokes into lines and that changed the profile of a sweep, only exact against mesh was compared.
