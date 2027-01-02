# Status

Where the work stands against the plan in [planejamento.md](planejamento.md), what is still open and what the agent evaluation has shown so far. Last updated on 2026-12-30; update it when a phase moves.

## Phases

| Phase | State |
| --- | --- |
| 0 · Foundation and viewer | done |
| 1 · MVP | done |
| 2 · Feedback and quality | built; one exit criterion not checked (see below) |
| 3 · Sculpting | built; the speed criterion is met, the shape criterion is not, on the five requests graded |
| 4 · Distribution | first release out as 0.1.0, not 1.0 |

## Open items

### What is pending, listed on 2027-01-02

One list of what is left, in the order it would be done. The sections below say more about each. Nothing here is started unless it says so.

**How agents are taught and measured** (from a review of the rounds so far by a session asked to read them as a specialist in how models learn; its judgement, none of it tested)

1. No more recipes added to the skill for each tool. A new tool says which kind it is: a shape the first build needs, a surface, or a correction. The first kind is adopted almost alone; the other two were not, because a session builds once and stops.
2. Fix the measure before changing more text:
   - Adoption with Sonnet by its exact id: three sessions for each request, the uses counted in `session.jsonl`, no grades.
   - Quality with Opus by its exact id: blind pairs, with the tool and without it (as `smooth` was judged).
   - Sonnet against Opus only in one round when a new generation of models comes out.
   - A list of requests in two turns, the second asking for a correction, where `grab` and the other corrections have an occasion.
   - `eval/run.py` has to hand a session a starting script and a second turn for this.
3. Hints from the server in the answer of `eval`, set off by the state of the scene, with the line to write.
4. `guide` by kind of work as well (cartoon, realistic, for a game, from a picture, over a mesh, for printing), and those sections leave the skill. When the list no longer fits in 4096 characters, `guide` searches by words.
5. A check of the shape that measures the rules of style of the skill and lists what breaks them with the name of the part, as `match` does for the outline: nothing thinner than a tenth of the body, each part a third into its neighbour, eyes half inside the head.
6. Take out the tool that is still not used after that.
7. No model trained for Barro alone.

**Comparing with pictures**

8. The same requests with words alone, to know what the picture gave.
9. One or two sheets that must be refused (a photograph, a three-quarter view).
10. The reference shown on the grading page beside the models of a round run from a picture.
11. The bands still past 0.04 counted beside the overlap in the report of a round.
12. `view` with `focus` giving the same region of the reference and of the model side by side.
13. Later: the inner lines of the reference drawn over the view of the model.

**Tools not built**

14. `inspect` warns about a relief lower than 0.4 mm at the height asked for.
15. Rotation of a part about a point (a pose; also asked for by the realistic style).
16. A stronger filter to soften one place of a mesh read from a file, where there is no number to change. Only with such a case at hand: `smooth` was removed on 2027-01-01.
17. How much a revision changed the silhouette, in `history` (see "Ideas for later").
18. Left out of the phases and still out: uniform remesh, adaptive octree, the `.sdf` format, a BVH for the shader, the `skeleton` primitive, `meshopt` for the frames, remeshing only the blocks that changed.
19. Not to be built, they need a mesh or a simulation: Pose, Cloth, Boundary, Multires, Dyntopo, Remesh and Face Sets of Blender. `hook`, `stretch` and `smooth` were built, compared and cut.

**Realistic figures and models for games**

20. For each: a rubric, a short list of requests and a baseline with Opus and a picture, before any tool. The defects the grader names choose the next tool.
21. Say what "a model for a game" means for Barro.

**The sister project that would animate the models**

22. Not started. Bones stay the output; what Barro could give is where they go, taken from the script.
23. One experiment of a day or two outside this repository: the rig of one model by an agent with the mesh alone and by one with the mesh and its `.barro`. Nothing enters Barro for it before that result; the one thing Barro would have to export is the part of each vertex.

**Release and housekeeping**

24. A release with what is on `dev` after 0.4.0 (the box, `along[...]`, export by part in the MCP, the small cell, the patterns of a relief), then the local production build. Issues 20 and 21 on GitHub are closed by it.
25. Left of issue 21: split locks and cut tips were not reproduced; the viewer and `inspect` still stop at 1016 cells.
26. `capsule_never_changes_faster_than_distance` failed once in a whole run and never again.
27. A list of requests kept in the repository, and a test mesh that can be kept there.
28. Whether the recipe of a shell with `layer` gives way to `pattern: cells`.
29. README, "Rounds compared": ask the owner before updating.
30. The job that runs the release again on macOS has not been seen running.
31. Grades the owner has not given: `mesh-opus56`, `sculpt-opus56`, `sculpt-opus56-b`.
32. A real print (see "Exit criteria").

### Exit criteria

- **Phase 2, a real print.** The plan asks for a figure modelled by the agent and printed without repair. Nobody has recorded doing it, and the owner has no printer. Four models were put through a slicer instead on 2026-12-23 (see "Four models in a slicer" below): that is a stand-in, not the print. The print, by a printing service or by someone with a printer, stays the condition for 1.0.
- **Phase 3, shape score.** The plan asks for the human shape grade to rise 0.5 point over the 20 requests. On the five requests run so far Sonnet is at 2.3 on both engines and Opus went from 3.9 to 3.4, but phase 3 ran with a good part of the language missing (see "The cut instructions"). With all of it delivered the grades are the same: 2.4 and 3.4. Nothing so far suggests the criterion would be met on the whole list. Either accept phase 3 on what it does deliver, or work on making the agent refine more before grading again. This is a decision for the owner of the project.
- **Phase 3, speed.** Met: the hand with five fingers renders in about 1 s in a release build (the limit is 2 s).

### Left out of phase 3

- **Uniform remesh.** Decimation already puts triangles where the surface curves, and since 2026-12-29 it keeps them even there (see "Issues from GitHub"); a remesh that makes every triangle the same size was asked for a mesh to bend with bones, which is the sister project's use, and was not built.
- **Adaptive octree in Dual Contouring.** Sampling is pruned by blocks, and the exported mesh has Dual Contouring vertices, but on a regular grid.
- **`.sdf` grid format.** Nothing reads it today.
- **A BVH for the GPU raymarcher.** The shader runs every instruction for every pixel; only sweeps are skipped by their box. Fine for the models so far, a cost that grows with the number of parts.
- **`skeleton` primitive.** Out of v1 by decision: the evaluation did not show agents failing to connect limbs.

### Left out of phase 2

- **`meshopt` compression of the frames** sent to the viewer.
- **Remeshing only the blocks that changed.** The viewer meshes the whole model again on every revision. With the GPU view the mesh matters less than it did.

### Ideas for later

- **How much a revision changed the silhouette.** Suggested on 2026-12-23 by a reader on AI Lounge, not built. `history` with `action: "diff"` would give, for each view (front, side, three-quarter, top), the overlap (IoU) of the silhouettes of the two revisions, as "the silhouette changed by X%". It lets the agent see when a fix for printing has spoiled the shape; no evaluation round has recorded that happening, nor looked for it. What to keep in mind:
  - `Shot::take` in `crates/barro-render/src/outline.rs` already draws the outline of a model in a given frame, and `Bits::overlap` scores two masks; both are private today. The two revisions must be drawn in one fixed frame: fitting each on its own hides a part that moved or a model that changed size.
  - Give the number for each view, not one mean: an arm that moves forward hardly shows from the front.
  - It is a note, never something to fix: often the edit is meant to change the silhouette.
  - `history_diff` in `crates/barro-mcp/src/main.rs` draws only the front and three-quarter views today; the side and the top would be drawn for the number alone.

### Phase 4

Started on 2026-12-22, with three decisions of the owner that depart from the plan:

- **Native binaries, not WASM.** The server uses threads, sockets and the viewer, which a WASM build would lose or need rewritten. A tag builds `barro` and `barro-mcp` for Windows x64, Linux x64 and macOS (arm64 and x64) and publishes them in a GitHub release; the npm package `barro-mcp` (`npm/`) is a launcher that downloads the binary of the machine, checks it against the checksum it carries and runs it, so `npx -y barro-mcp` still works without installing anything. Linux arm64 has no binary. `planejamento.md` was not changed.
- **The first release is 0.1.0.** 1.0 waits for the exit criteria still open above (a real print, the shape criterion of phase 3).
- **`barro-mcp` is the name on npm**; `barro` was taken there. Nothing is published to crates.io: `cargo install --git` works without it.

Checked on Windows against a local stand-in for the release: download, checksum, a tampered binary refused with nothing installed, the command line exporting a model and the server answering `initialize` through the launcher, with nothing but the protocol on standard output.

Still open:

- A release published without a token: the workflow no longer reads `NPM_TOKEN` and counts on the trusted publisher that the owner sets for `barro-mcp` on npmjs.com (repository `Hekxagonal/barro`, workflow `release.yml`, `npm publish` allowed). A run of the workflow started by hand now asks npm for that permission and publishes nothing (the job `npm-trust`): on 2026-12-26 npm answered that it trusts the workflow for `barro-mcp`. The publication itself is only proved by the next release.
- The macOS and Linux binaries were never run by a person; the workflow runs each one on its runner except the macOS x64 one, which is cross-built.
- Release 1.0.

Publication was put off on 2026-12-22, the owner waiting for npm to fix its login. Prepared meanwhile: the workflow publishes to npm in a job of its own, after the GitHub release, so that it can be run again alone; each build is also run through the npm launcher; and the gallery is the project page, which now shows six models of Opus from the baseline of the new series (the wizard, the octopus, the turtle, the detailed dragon, the mud monster and the mouse), all of them in `examples/`.

Version 0.1.0 went out on 2026-12-22: the tag `v0.1.0`, the GitHub release with the eight binaries, and `barro-mcp@0.1.0` on npm. Checked from an empty folder with `npx`: the command line exported the turtle watertight and the server answered `initialize`. Two things to know for the next one: the macOS runners were short that day and their jobs were cancelled before starting, twice, so the cancelled jobs were run again (`gh run rerun <id> --failed`); and npm refuses a token that does not have "bypass 2FA", after which only the `npm` job is run again. npm keeps a placeholder version `0.0.0-stage` beside 0.1.0; `latest` is 0.1.0.
- Version 0.2.0 followed on 2026-12-29, from the branch `sculpting-tools`: modelling from a picture, `layer`, `grab`, `within`, `guide`, the newer print checks and the faster viewer (see `CHANGELOG.md`).
- Issue 19, after 0.3.0: a `lock` or a band with `on:` lies flat on the shape. Its width follows the surface, across the line, where its middle is on the shape, so a lock that leaves a parting sideways and then falls no longer stands on its edge, and where it leaves the shape it hangs with the lie it had there; `towards` counts only for one that never comes near the shape. Found in a head of long straight hair where 256 of 330 locks were more than 40 degrees off the surface. The issues 20 (copies along a line) and 21 (a small cell for a long thin part) wait: the first for the 3D reference, which says where a parting is.
- The release workflow starts its own cancelled jobs again (the job `again` and `rerun.yml`), since GitHub had no macOS machine for the 0.2.0 and the 0.3.0 at the first try. Written on 2026-12-30 and not seen at work yet: it takes a job cancelled for want of a machine to try it.
- Version 0.3.0 followed on 2026-12-30, from `main` after #15 and #16: coils, `lock`, `on:`, `copies`, the band, the fixes for the issues 9, 10 and 12, the faster `inspect` of loose pieces and the exact view with boxes (see `CHANGELOG.md`).
- Version 0.4.0 followed on 2026-12-31, from `dev`: `mesh` to build on a model made elsewhere, `offset`, `keep`, `only`, `mm`, the fit in `inspect`, the paths a mesh is read from, and the issue 19 (see `CHANGELOG.md`).
- Modelling from a picture was built on the branch `dev` (see "Modelling from a picture" below), for after this release.

### The grading page

Asked for by the person on 2026-12-18, outside the phases of the plan: a way for an agent to show several models and get grades back.

- The MCP tool `grade` takes up to 48 models (a name, an optional group and a `.barro` file or a script) and up to 8 grades (a name and an optional description), builds each model in an engine of its own and puts them on the page `/grade` of the viewer. Called without models, it waits for the person and returns the grades, the notes and the comment, as lines and as JSON. The tool is only offered when the server runs with `--viewer`, so the evaluation sessions, which run without it, see the same five tools as before.
- The page draws the models side by side, Exact or Mesh, in the four view modes, and turns them together. Grades go from 1 to 5 in steps of 0.5; one left out comes back as not graded.
- With this the viewer is no longer strictly read-only, as the plan says: a page can send grades. They go to whoever put the models up (`Viewer::answer`), never to the core, and the request is refused from another origin. `planejamento.md` was not changed.
- Checked in a browser with WebGPU on the wizard, the octopus and the turtle, through the real binary over stdio: both surfaces, clay, parts and silhouette, turning together, grades with a half, a note, and the answer arriving at the client.
- From 2026-12-18 the person grades the rounds on this page: `python eval/grade.py page` drives the server over stdio, puts every request on one sheet, a row for each with its models under shuffled letters, and writes the `grades.md` that `score` reads when the person sends with every grade given. For that, also on 2026-12-18, a model got a `group`: models of one group share a row under its heading, a name only has to be new within its group, the limit went from 12 to 48 models, and the page draws only the models on screen. A model session still grades the pictures of `sheet`.
- Not done: the tool itself does not shuffle or hide names (the script does it), and `barro` itself has no command that opens the page.

### Modelling from a picture: built, one round run

The plan is in [reference-image-plan.md](reference-image-plan.md). On the branch `dev`, from 2026-12-23:

- **Built (step 1 of "Order of work"):** `barro-render/src/outline.rs` cuts a sheet into its figures, reads their proportions, finds where the outlines agree most with the model, lists the bands that differ with the part to name, and draws the three images; `View::Back` and `View::Left`; `Program::leading_part`; in the CLI `barro reference <picture>` (the look, and the set with `--views`), `barro run --reference sheet.png=front,right,back --view out.png --mode match` and `barro run --turnaround sheet.png`. The eleven tests of the plan pass, with two more.
- **Built (step 2):** the tool `reference` of the MCP server (look, set, what is set, clear), `mode: "match"` of `view`, one sentence in `INTRO`, and a test over stdio. The server reads a picture from any path on its machine, as `grade` reads scenes, PNG or JPEG up to 20 MB: the choice the plan left open, taken on 2026-12-23 because it is the rule that already exists; `--reference-dir` was not added. The picture of the look is sent at 1024 pixels at most.
- **Built (step 3):** the section "From a picture" of `skills/barro/SKILL.md`, written on 2026-12-23 after the owner saw the trial below and said to go on: the check, the set, the first masses from the numbers, `match` and when to stop, with the request for an image model, what to keep in it and what to adapt. Its numbers (0.99 for a model against its own sheet, 0.6 to 0.7 for another figure of the same kind) are the ones of the trial.
- **Built (step 4):** `eval/requests-reference.txt` with the five sheets of the trial in `eval/references/` (the wizard, 5, is optional); `eval/run.py` reads `request | picture=views`, copies the picture into the folder of the session, tells the agent its name and not its views, allows `reference`, and leaves `match.png` and `match.txt` of the final model; `barro eval-report` counts sets, whether the views were named as listed, the calls of `match` and the overlap of the model left. Not done from the plan: the list has no sheet that should not pass, the words-only pair has no list of its own, and the grading page does not show the reference next to the models.
- **Different from the plan:** a picture is read at 2048 pixels on its longer side, not 1024, so that a model against its own turnaround reaches 0.99; a large shape is always a figure of its own and only small shapes are grouped by column, because on a real sheet the tail of one figure reached under the wing of the next; the coarse search is followed by a finer one on the full images; the look and the set have a command of their own, `barro reference`, since they need no scene.

The trial on real sheets (step 2 of "Trying it without paid sessions"), with five sheets the owner made from the requests of 2026-12-22, written without a picture attached: a bear, a rabbit, a baby dragon, a puppy on four legs and a wizard with a staff, a cape and a satchel. One sheet each, 1376 x 768, from one image model.

| | bear | rabbit | dragon | puppy | wizard |
| --- | --- | --- | --- | --- | --- |
| plain background, no shadow, no text | yes | yes | yes | yes | yes |
| cut into 3 figures | yes | yes | yes, after the change to grouping | yes | yes |
| front and back after mirroring | 0.99 | 0.98 | 0.99 | 0.99 | 0.94 |
| a figure more than 10% off in height | no | no | no | no | no |

- The views of a generated sheet agreed far better than "Open risks" feared, on these five. The wizard is the lowest because of the staff and the satchel, which is the asymmetry the request asked for.
- Known answer: the mouse of `examples/` against its own turnaround gives 0.99 in the four views and no line. Against the example scenes of another shape (the dragon and the wizard of `examples/` over the sheets of the trial) the overlaps are 0.57 to 0.71 and the five lines of each view name wings, tail, brim and staff where a person would.
- `--mode match` takes about as long as `--mode silhouette` on the same scene (3 s for the mouse, 12 s for the wizard of 39 parts, on 4 slow cores): it draws each view twice at 512 pixels, once to place the reference and once in the frame that holds both.
- Not tried yet: sheets from a picture of the user's (these came from words alone), a kept pose, an object, sheets that should not pass, the check by an agent, and modelling one sheet by hand from the text of `match` alone. No threshold was changed by the trial; `POOR` (0.90) was not reached by any sheet.

#### The first round with pictures, 2026-12-23

`--requests eval/requests-reference.txt --only 1-4`, with the skill, 60 mm, one session a request; the wizard (5) was left for later by the owner. Folders `reference-opus56` and `reference-sonnet56`; the two rounds ran at the same time, so the minutes may be a little high. No client log has a line with `truncated`. The round cost 3.31 USD (2.18 and 1.13).

| Round | Model | Scripts without error | Evals per session | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- |
| `reference-opus56` | Opus 5.6 | 18 of 19 | 4.8 | 8149 | 0.55 |
| `reference-sonnet56` | Sonnet 5.6 | 25 of 27 | 6.8 | 8672 | 0.28 |

All eight sessions exported, set the reference once and named the three views as listed. `match` was asked 2 to 6 times a session by Opus and 2 or 3 times by Sonnet. Overlap of the model left with the true views (front, right, back), and the grades of the owner on the grading page (`eval-runs/grades-reference-1`, shape / finish, `eval/rubric.md`, no notes written):

| Request | Opus 5.6 overlap | Opus 5.6 grades | Sonnet 5.6 overlap | Sonnet 5.6 grades |
| --- | --- | --- | --- | --- |
| a bear cub | 0.97, 0.97, 0.97 | 5 / 5 | 0.95, 0.96, 0.95 | 5 / 4 |
| a rabbit | 0.96, 0.96, 0.96 | 5 / 5 | 0.93, 0.92, 0.93 | 4 / 5 |
| a baby dragon | 0.95, 0.94, 0.95 | 5 / 5 | 0.94, 0.93, 0.94 | 5 / 5 |
| a puppy standing on four legs | 0.96, 0.97, 0.96 | 4 / 5 | 0.94, 0.93, 0.94 | 4 / 5 |
| mean | | 4.75 / 5.00 | | 4.50 / 4.75 |

- Agents made the check and named the views right on every sheet; but every sheet of the list should pass, so this says nothing yet about a sheet that should not.
- Every model ends between 0.92 and 0.97 of overlap, far from the 0.6 to 0.7 of another figure of the same kind: the agents did follow the outline.
- The grades are the highest of any round, but this is a new series with four requests and one session each: it is not compared with the cartoon rounds, and there is no words-only round of the same requests to say how much the picture gave. That pair is the next thing to run if the gain is to be measured.
- The puppy is the only request at 4 in shape for both models.

The wizard (5), run the same day once the owner approved it, into the same folders; the two sessions ran at the same time and took 15 to 17 minutes each, against 1 to 5 for the others. It cost 1.91 USD (1.16 and 0.75), about twice what was said beforehand. Graded on a page of its own (`eval-runs/grades-reference-2`).

| Model | Evals | Looks | `match` asked | Overlap (front, right, back) | Grades (shape / finish) |
| --- | --- | --- | --- | --- | --- |
| Opus 5.6 | 6 of 6 clean | 14 | 2 | 0.93, 0.93, 0.90 | 5 / 5 |
| Sonnet 5.6 | 13 of 13 clean | 16 | 3 | 0.92, 0.85, 0.89 | 5 / 5 |

- Both set the reference once and named the views as listed. With the wizard the rounds stand at 24 of 25 scripts without error, 5.0 evals and 0.67 USD a session for Opus, and 38 of 40, 8.0 and 0.38 for Sonnet; the ten sessions cost 5.22 USD.
- Over the five requests the owner's grades are 4.80 / 5.00 for Opus 5.6 and 4.60 / 4.80 for Sonnet 5.6. Opus is never behind on a request; with one session each the difference is small.
- The project page shows four scenes of this round, chosen by the owner and kept in `examples/` as `*-from-picture.barro`: the wizard, the bear cub and the puppy of Opus 5.6 and the baby dragon of Sonnet 5.6. The wizard is the model at the top of the page, and a section of its own sets two dragons side by side: the one of the cartoon series, asked for in one long sentence, and the sitting dragon below, asked for in the same sentence with a sheet.
- The sitting dragon (request 6), added the same day so that the page compares like with like: the sentence of the dragon of the cartoon series, with a sheet the owner generated for it. One session each, 1.76 USD (Opus 1.21, Sonnet 0.55); both set the reference once, named the views as listed and asked `match` 4 times. Overlap (front, right, back): Opus 5.6 0.94, 0.89, 0.94; Sonnet 5.6 0.89, 0.87, 0.89. The owner chose the one of Opus for the page without knowing which was which; no grades were sent. The tail of the sheet curls on the side opposite to the one asked of the image model, the same in the three views. The words-only dragon of the page is of Sonnet 5.6, so that pair also differs in the model.
- The owner's comment on the wizards: both came out perfect, the one of Opus the better, and what differs from the picture is only the detail inside the outline. That is what `match` does not measure: the next gain is there, not in the outline.
- The lower overlap of the wizard, the one sheet that is not symmetrical, did not cost it a grade.

### Four models in a slicer

On 2026-12-23 the dragon, the octopus, the wizard and the turtle of `examples/` were exported at 60 mm and sliced with PrusaSlicer 2.9.8 from the command line (0.4 mm nozzle, 0.2 mm layers, two perimeters, 15% infill, no printer profile), once without supports and once with them at 45 degrees. No real print was made.

| Model | Size, mm | Without supports | With supports | The slicer warns of |
| --- | --- | --- | --- | --- |
| dragon | 67 x 42 x 60 | 12 g, 1 h 25 | 20 g, 2 h 12 | floating bridge anchors, low bed adhesion |
| octopus | 83 x 75 x 60 | 30 g, 2 h 11 | 35 g, 2 h 44 | low bed adhesion |
| wizard | 40 x 31 x 60 | 9 g, 0 h 56 | 17 g, 1 h 36 | low bed adhesion |
| turtle | 105 x 151 x 60 | 90 g, 5 h 28 | 113 g, 7 h 19 | collapsing overhang, low bed adhesion |

- The slicer took the four meshes without repair, each as one closed solid with the sizes Barro reports, and no layer lost a wall.
- All four want supports, and `inspect` said nothing: it had `issues` empty for each. In the wizard and the dragon the supports go from the bed up to 40 mm, under the parts that break when they are removed; in the octopus and the turtle nearly all of them are in the first 20 mm.
- `inspect` now names the parts that need supports, as a note and not as something to fix: `overhang.supports` lists each part whose surface faces down at under 30 degrees, more than 2 mm above the bed and over at least 10 mm2, with its area and height, and `notes` says it in a sentence the agent passes on. On these models it names the brim of the wizard's hat (309 mm2), the rim and the head of the turtle, and the snout of the dragon. It is stricter than the slicer, which supports everything under 45 degrees: the wings of the dragon are not named, and the slicer supports them.
- The slicer warns of low bed adhesion on all four while `inspect` says each stands. The cause, found on 2026-12-24 with test pieces: a slender member that stands on the bed by a small patch of its own, which the nozzle can knock loose before it joins the rest. Square posts sliced alone get the warning from these heights on: 4 and 6 mm wide at 10 mm or less, 8 mm wide at 20 mm, 10 mm wide at 40 mm, 12 mm wide at 60 mm; 15 mm wide gets none up to 60 mm. A leaning post and a cone that widens upwards get it too; a ball on a small flat and a post joined by a leaning limb with a wide foot do not. In the models the patches are the staff of the wizard (4.3 mm across, standing for most of the height), the toes of the dragon (3 to 4 mm), the tail and the claws of the turtle (2.7 to 4.4 mm) and the ends of the tentacles of the octopus (10 mm on the narrow side). Cutting the base a little higher takes the warning away on three of them: the octopus at `y: 0.08` instead of 0.05, the dragon at 0.03 instead of 0, the turtle at 0.1 instead of 0.02. The wizard keeps it at any cut, because of the staff.
- `inspect` now reports it, with a height (first on 2026-12-24, measured again on 2026-12-26). What touches the bed is found in a slice of the field 0.25 mm fine, so a claw of 3 mm is seen on a model of 150 mm. Each patch is followed upwards until its part joins another, and what counts is how far the part goes from the patch before that, up and sideways: a tentacle or a tail that lies low goes far without rising. A patch is listed in `base.slender` when that reach passes its area times its narrow side over 62 mm2 (over 42 mm2 when it is the only patch on the bed, as the posts above), and it stays on its own for more than 0.3 mm, a layer or two. It is an issue, with three ways out: cut the base higher, thicken the part at the bed, or a brim.
- Against the slicer: of the 28 pieces used to set the numbers, it agrees on 25 (9 of the 12 the slicer warns of, all 16 it lets through), and on 8 of 8 examples that were not used (`mouse`, `mud-monster`, `mushroom` and the five from pictures). The margin is thin: the slicer refused feet up to 57 mm2 on that measure and let through feet from 68 on.
- Open: three pieces get the slicer's warning and not this one. The octopus as first made, whose tentacles measure 70, above a post of 68 that the slicer lets through: one number does not separate them. And a piece on a single patch that leans, or that widens upwards: the slicer weighs what hangs beyond the patch.
- Most examples now have this issue: those with paws, toes, a staff or a tail on the bed. They were not changed.
- Open: a low, wide model asked for by its height comes out large. The turtle at 60 mm tall is 151 mm long and 90 g.

### The four models fixed from what `inspect` says

On 2026-12-24 a separate session, with the command line and no slicer, was asked to fix the four models from what `inspect` reports and from the base cuts found above, into copies in `eval-runs/print-fix/` (not versioned; `examples/` did not change). It changed one line in each: the foot of the wizard's staff moved into the hem of the robe, the tip of the turtle's tail became thicker and lies on the bed, and the base of the dragon and of the octopus is cut at 0.03 and 0.08. Sliced again the same way:

| Model | `inspect`, to fix | The slicer before | The slicer after |
| --- | --- | --- | --- |
| wizard | 1, then 0 | low bed adhesion | no warning |
| octopus | 0, then 0 | low bed adhesion | no warning |
| dragon | 0, then 0 | floating bridge anchors, low bed adhesion | floating bridge anchors |
| turtle | 1, then 0 | collapsing overhang, low bed adhesion | the same two |

- Size, weight and time moved by under 2%, and each is still one closed solid.
- Where `inspect` reported the part, the fix it led to cleared the slicer (the wizard). The dragon and the octopus were cleared by the higher cut, which `inspect` did not ask for: the session was told the numbers.
- The turtle was the case the check missed: with the tail fixed, `inspect` had nothing to fix and the slicer still warned. The check as it is since 2026-12-26 reports that copy too, for the tail, which lies low and goes 17 mm before it joins the body, and for two claws of 3 mm. The session had left the cut where it was, since the 0.1 that passes the slicer takes 4.5 mm off and the claws with it.
- What is left on the dragon and the turtle is about supports, which `inspect` gives as a note.

### What a scene is for

The print checks only make sense for a piece that will be printed, so a scene can now say what it is for (2026-12-24, asked for by the owner): a line `target display` turns them off, and `target print`, the default, keeps them. The line is a statement of the language, the engine keeps it with the scene (`Revision::target`, written back at the top of the scene text when it is not the default), and `inspect` in the server, the command line and the viewer reads it. With `display`, `inspect` still measures everything and still reports pieces that do not touch.

- Only these two targets exist. A target for games comes with the checks of its own (quads, a triangle budget), not before.
- `export` is as it was: it still asks for a height and does not look at the target.
- The description of `eval` had 4 characters left under the limit of the client, so its first sentence lost what the scene section of the language already says (redefining and `remove`).
- The evaluation rounds do not use the line, so they are judged as pieces to print, as before.

### A box, on 2027-01-01

Asked by the owner: every shape was round (`sphere`, `ellipsoid`, `capsule`, `sweep`), so a crate, a book or a gift had no way to be made. `box(at: (0, 1, 0), size[0.4, 0.5, 0.45], round: 0.05)` is a box along the axes with round edges and corners.

- **The form.** `size` is the three half-sizes, from the centre to the faces, because that is what `size` already is for an `ellipsoid`: the two fill the same space, and one is turned into the other by changing a word. `round` is the radius of the edges, from 0, which is sharp, to the smallest of `size`, and the faces stay where `size` puts them whatever it is. Left out it is a fifth of the smallest half-size (`SOFT_EDGE`): soft, as asked. The anchors are those of any part with a box (`top`, `left`, `local`, `surface` and the rest).
- **The field.** A new instruction, opcode 25: the exact distance to a rounded box (`ops::rounded_box`), in `Program::run` and in `map` of `sdf.wgsl`, with the same numbers (the centre and the radius, then the half-size less the radius). It is a distance, so it needs no shorter step. The table of `Program::bytecode` gained the rows of 23 and 24 (`offset` and `keep`), which were in the code and not in the table.
- **Where it is documented.** In the core, with the other shapes: one line of the `## Shapes` block of `spec.md`, which is in the description of `eval`. A primitive an agent has to ask `guide` for is a primitive it does not know it has, and the line fits: the test of the 4096 characters passes. The reference has its row, the skill says when to reach for it and what `round` to give.
- **Checked.** The distance against the faces, the inside, a corner, that it never changes faster than the point, its bounds and its bytecode; the language (the default, 0, the most, a cube from one number, the anchors, five refusals); `examples/gift.barro`, a gift with a lid, a ribbon and a bow, which the tests of the examples mesh at every resolution, smooth and sharp; and in a browser with WebGPU three boxes side by side (sharp, soft, rounded all the way, one of them carved), the same in Exact and in Mesh, with nothing in the console.
- **Left.** There is no rotation, as for an ellipsoid: a box that leans is not made (a `twist` or a `bend` turns one, at the price of a field that is not a distance). The sharp box is sharp in the export, which places its vertices on the edges, and a little cut in the preview mesh of the viewer, which does not. The gift is not on the project page (`page/update.py` has its own list). No evaluation round was run with it.

### More sculpting tools

Started on 2026-12-26, from the brushes and modifiers of Blender (its official MCP server has no sculpting tool of its own: modelling there is Python). Three were built, the simple ones first; none has been through an evaluation round yet, so nothing says whether an agent uses them well.

- **`layer`**: a brush that raises a band with a flat top and a soft edge, or sinks a panel with a negative `by`. A plate of a shell, a belt, a cuff: `inflate` always gives a round bump. Its edge is steep, so it moves the surface by 0.2 of its radius at most, half of what the other brushes take, and 0.15 when `by` is left out.
- **`stretch`**, removed on 2026-12-29: a fourth deformation along the centre line, `by` from 0.25 to 4, whose end and anchors followed. No session used it in three rounds (text, picture, and a correction that asked for a longer neck, where the session moved the points of the `sweep` and lifted the head by hand): it only beat new numbers when everything at the tip hung from the anchors of the limb, and sessions mix anchors and coordinates. Instruction 19 of the bytecode is free.
- **Where each part is**: every entry of `parts` in the report of `inspect` now has `center`, the middle of the box of the part, beside `size`.
- The sculpting section of the spec goes into the instructions of the server and was at the limit of 4096 characters: three sentences and the alignment of the comments were shortened to fit the two new lines. The next tool will need text moved out, not trimmed.
- Checked in the viewer on a scene with both: Exact and Mesh draw the same band, plate, sunk panel and stretched neck.
- **`grab`** (2026-12-26): pulls what is within `r` of a point along a direction, whole at the point and nothing at `r`, on a model that is already joined; `both_sides` repeats it. A pull is at most 0.4 of `r`. No formula gives the way back, so the engine and the shader both find it in four corrections. The distance read through a grab is scaled only as much as it has to be and smoothly: a plain scale inside the region left a faint ring on the surface at its edge.
- **`within: part`** (2026-12-26): keeps a brush or `noise` inside one part of a joined model. The mask is whole up to as far as the brush moves the surface, then fades over half an `r` (one `scale` for `noise`), so a mask that ends at the surface does not cut what was raised. It costs a second evaluation of that part. A stroke that never enters its mask is an error.
- **`guide`, a seventh tool** (2026-12-27): the server's instructions and the description of `eval` were both at the 4096 characters the client keeps, so no operation could be added. Now the description of `eval` has only the core of the reference (shapes, `blend`, `carve`, `mirror_x`, `flat_base`, `hollow`, anchors, scene, example: about 3350 characters) and the instructions list four groups, one line each (about 2560 in all): `junctions` (`at` and `r`, `k[...]`, `inward`), `deformations`, `brushes` and `relief`. `guide(topic)` returns the section of `spec.md` of that group, whole; the answer of a tool is not cut. `spec.md` is still the one source, and `barro spec` prints all of it.
- So that an agent that never calls `guide` does not stop sculpting: the line of each group names its operations and what they are for; step 3 of the instructions asks to read a group before its first operation; an error on a line that uses a group not read yet ends with `guide(topic: "...")`; and once in a session, an `eval` that leaves one joined model of 8 shapes or more with no sculpting says that the surface is sculpted and points to the brushes. The session keeps which groups were read.
- `barro eval-report` has two new columns: `guides` (groups read) and `sculpted` (sculpting operations in the scene left). `eval/run.py` allows the new tool.
- Counted in a round on 2026-12-28, under "The round with `guide` and the examples" below. A round with an older engine needs a `--skill` file that carries the texts of the groups.
- Each `grab` is one of the eight deformations a part may have inside each other. Several in one instruction would lift that; not done.
- To fit the two in the instructions of the server, the one-line examples of `pinch`, `twist`, `stretch` and `layer` were shortened and one clause of the intro, which the answer of `eval` already says, was removed.
- The shader of the exact surface stopped building on an Intel GPU (Direct3D answered `DEVICE_REMOVED` when the pipeline was made, and the viewer fell back to the mesh without a word on the page). Every call of `map` is a copy of the whole field in the compiled shader, and there were 15. Now there are 6: the normal and the curvature sample in a loop, and colour and curvature share one sample. The pipeline is made in about 1 s where it took 7 to 9. Keep the calls of `map` few; a new one is a reason to test on an integrated GPU.
- The curvature view of the exact surface takes out what the field does along the normal and divides by its slope, so a deformation that scales distances (`grab`, `taper`, `bend`) does not colour the surface by itself.
- Checked in the viewer on a scene with both: Exact and Mesh draw the same, in colour, clay and curvature. The ring around a strong grab in the curvature view is real: the pull fades to nothing with a smooth slope but not a smooth curvature.
- Still to build, in this order: a hook, relief with a pattern (scales, cells), and a local smooth, which is the hardest because a field has no neighbours to average.

### Turning a model without stutter

Reported by the owner on 2026-12-28: turning a model in the viewer or on the grading page stuttered, with the GPU at 100%. Exact walked the rays of the whole picture again for every step of the drag and sent each picture without waiting for the one before, so several piled up on the GPU; the grading page did that for every card on screen.

- While the camera moves, the mesh stands in for the exact surface; the exact one is drawn when the camera settles. Until the mesh arrives, coarse exact pictures follow the camera.
- `sdf.js` draws a picture in bands, each sent when the one before is done, and gives it up when a newer one is asked for. The canvases of a page take turns.
- The mesh now has the clay of the shader, so the colour does not jump when one takes the place of the other.
- Measured in Edge on an RTX 3050 Laptop, dragging for 4 s at about 1.4 million pixels: the wizard went from 3 pictures in the whole drag, each about 4 s late, to one for every step of the drag, with the GPU mostly under 30%. The exact picture is there about 1.7 s after the release (the wizard and the dragon), 0.4 s for two spheres.
- The exact picture itself costs what it did, about 1 s of GPU for the wizard; in clay about two thirds of it is `openness`. A shader written out for one model instead of running the bytecode took 50 s to compile, and a stack without colours saved 8%: neither was kept.

### Issues from GitHub

The four issues open on 2026-12-29, fixed or answered on the branch `claude/github-issues-32544f`.

- **#9, thin triangles in a thinned mesh.** Merging edges by the quadric error alone thins a tube along its length, where nothing is lost: on four fingers on a palm at 200 cells, 14% to 30% of the triangles had a shape under 0.3 (4 * sqrt(3) * area over the sum of the squared edges, 1 for an equilateral one), and a few had no area at all after `refit`. A merge now also costs what it worsens the shape of the triangles around it, where the surface curves, and one that leaves a triangle with a shape under 0.02 is refused. Measured at 30%, 10% and 3% of the triangles on the fingers, the open hand, the mouse, two spheres and a shape with cut edges: under 1.2% below 0.3 everywhere (0.2% to 1% on the fingers), no triangle under 0.02, and the triangles a few hundredths of a cell farther from the surface (0.025 to 0.043 of a cell on the fingers at 10%). A flat face is thinned as before, needles included: they cost nothing there. Thinning takes up to twice as long (0.3 to 2.7 s for 110 to 270 thousand triangles). Not built from the issue: an isotropic remesh, a line about triangle shape in `inspect` (it judges the model, not the mesh) and merging the few thin triangles of a mesh that is not thinned (1 in 10,000 on the hand, none without area).
- **#10, the scale of a thin part.** `inspect` took the scale from the height of its own mesh (smooth, 160 cells) and the export from the height of its own (sharp, at the resolution asked): two numbers, and both wrong for a strand whose tip is thinner than a cell, since the mesh is shorter than the model. For the strand of the issue `inspect` said 1092 and the true scale is 983.28. The size of a model is now measured on the field (`Program::extent` in `crates/barro-sdf/src/extent.rs`): the samples of a grid of 96 cells that are next to the surface are moved onto it, and from the outermost of them on each side the surface is climbed as far as it goes, to about a millionth of the longest side. `inspect` reports that size and its scale, with six digits, and the export scales by the same number at any resolution and prints it. On the 15 scenes of `examples/` the measure agrees with a sharp mesh of 400 cells within 0.06 of a cell of that mesh and takes 5 to 900 ms. What changes for a print: the mesh is no longer stretched to the height asked, so a mesh that lost a tip, or a hair of its top to thinning, is that much shorter (0.02 mm in 40 on two spheres thinned to 8000 triangles). What the measure can miss is a spike under a cell of that grid tall on a flat face thousands of cells wide. The answer of the MCP tool `export` was not changed.
- **#12, the parts of a model in one run.** Built in the command line, for a model printed in pieces as much as for the hair of the issue: `--each-part` writes each shape of the scene that is not joined to another (the roots) as an object of its own, meshed on a grid of its own, where it is in the model and at the scale of the whole model (`export_in_place` in `crates/barro-mesh/src/export.rs`): one named node for each in a GLB, one `o` in an OBJ, one object in a 3MF, one file for each in STL; `--part <NAME> --in-place` does it for one part of any scene, where `--part` alone still exports the part by itself, as tall as `--height`; and `--cell <MM>` gives the resolution as the side of a cell in millimetres, for the whole model or for each part, refused with the smallest cell that fits when it asks for more than 1016 cells (changed by #21 below). With the scale of #10 the parts fit together again without measuring anything. The same in the MCP tool `export`, asked by the owner on 2027-01-01: `each_part`, `in_place` (with `part`) and `cell_mm`, with the meaning and the refusals of the command line (`cell_mm` with `resolution`, `each_part` with `part`, `in_place` without `part`, `with_mesh` with either), the file `parts.<format>` when no `name` is given, one line for each part in the answer, and a test over stdio. Not built: exporting every named part of a scene that is one shape (only the roots are parts that add up to the model); and the adaptive octree for thin parts. On the third, a lock of five curled strands of 24 points, 1.3 mm of radius in 120 mm, exports in 1.1 s at 300 cells with every triangle and 1.6 s thinned to 4000 (release build, 0.2.0 plus these fixes), against the 6 to 11 s the issue measured with 0.1.0: no case here asks for it yet.
- **#21, a small cell for a long thin part, on 2027-01-01.** The cause was the one the issue names: `--cell` was refused past 1016 cells along the longest side (`MAX_RESOLUTION`), because the mesher holds the whole grid, which for a compact model of that many cells is gigabytes. A lock 0.75 m long could not have a cell under 0.74 mm. The limit is now about the surface. A grid of more than 160 million samples is kept as the blocks of 8 samples a side that the surface passes near (`Blocks` in `barro-mesh`): an octree of single samples finds them, as `sample_grid` finds its own, each is sampled where the whole grid has its samples, and the vertices and the faces are the ones of Surface Nets on the whole grid, to the last bit and in another order, which a test holds (`extract_in_blocks` against `extract_shifted`, smooth and sharp, with the step that pulls touching sheets apart). An export by `cell` may ask for 16384 cells along a side (`MAX_CELLS`) and is refused when the surface takes more than 250,000 blocks (about 1 GB with the mesh being made) or the box more than 32 million; the refusal names the smallest cell the piece can have, found on the finest grid that can be looked at, and says to export it in parts. A grid that was allowed before (1016 cells or fewer) is never refused, and takes less memory than it did. Measured in release on a lock 1 unit long and 0.01 wide, exported 750 mm long: 0.75 mm, 89,036 triangles in 0.15 s; 0.4 mm, the cell of the issue, 315,644 in 0.5 s and 32 MB; 0.2 mm, 1,271,232 in 2.1 s; 0.1 mm, 5,096,244 in 9.3 s and 539 MB; 0.06 mm, 14,170,944 in 28 s and 1.35 GB; under 0.046 mm it is refused by the count of cells. All watertight, in one piece. The mouse at 100 mm and 0.1 mm, which was allowed, is the same 5,018,356 triangles in the same 34 s; at 0.05 mm it is refused with 0.100 mm as the smallest. `--resolution` and `extract` still stop at 1016. Left: the viewer and `inspect` do not use more cells than before; the two other things the issue saw in the same export (15 of 428 locks in two pieces, tips that end cut) were not reproduced here: both are what a cell larger than the strand does, and the loose lock above is whole at every cell tried, but the export of the issue was not run again; the time is the limit one meets first (all of it is the field, sampled once for each of up to 8 placements of the grid when a mesh has pinched edges).
- **#20, copies along a line, on 2027-01-01.** `copies` takes `along[...]` in place of `around` and `spread`: the points of a curve, drawn as a `spline` is, on which the copies start, evenly from its first point to its last. The form is a list with a name, as `spline[...]`, `radius[...]` and `k[...]` are, and sits where `around: point` sits, so a line reads "copies: 22, along[...]" as it reads "copies: 18, around: head.center". Each copy is the line as written moved to its place and turned about `axis` by as much as the curve has turned across it since the place nearest to where the line as written starts, so one writes the lock where it is on the curve and not at an end of it. Turning about `axis` alone is the choice that makes both cases of the issue right with `up`: a fringe along a hairline, which bends in plan, points out of the forehead all along it, and hair along a parting, which bends over the top of the head, is not tipped forward and back but keeps falling down. `both_sides`, the word the brushes already have for the other side, sends every other copy to the other side of the curve, as its mirror image in the plane through the curve and `axis`, with what winds winding the other way: the copies leave a parting in turn to one side and the other, which is not the row of head-on pairs a lock joined to its `mirror_x` gives. `vary` and `seed` are the same draws (the place in the fan is the place along the row, and never past an end), `on:` is applied to each copy, and 64 copies and 384 strands are still the most. Refused with what to write: `along` with `around` or `spread`, `both_sides` without `along` or without `copies`, a list of fewer than two points or with two the same, and a curve that runs along `axis` all the way (a mane down a neck wants `axis: back`). In the spec (group `copies`, two examples a test builds), the reference and the hair recipe of the skill, which now has the parting and the fringe along the hairline beside the fan from the crown. Seen in the four views and in the viewer, Exact against Mesh: a head with a cap, 14 copies of a lock of 3 strands along a parting to both sides and 7 along the hairline, no seam at the parting and no scalp through it. Left: the copy nearest the line as written is on the written side only when it is the first, the third and so on, and no copy is exactly the line as written unless its start is a place of the row; the places are even along the curve, with no way to crowd them at one end; on a real head the curve is given with points of the stand-in, as the locks are laid on it, and that was not tried on a mesh; no evaluation round was run with it.
- **#11, a shape for locks of hair.** The shape of the issue was not built: a new shape and its parameters are for the owner to decide. Four things were proposed, and the owner chose the first, which is built: a `sweep` that winds around its line with `turns` and `amplitude`, for a curled tail, a spring or a spiral horn as much as for a lock. It is sugar of the language: `wound` in `crates/barro-lang/src/spline.rs` moves the points of the curve onto the coil, with the side it starts on carried along the curve without turning about it, and the result is the `Node::Sweep` there was, so the field, the shader and the mesher did not change. `amplitude` is one value or a profile like the radius (a first 0 starts the coil on the line); `turns` is at most 10 and its sign is the hand; a coil takes up to 256 cones where a plain sweep takes 128, and a spring of 5 turns draws its four views in 2.4 s where a body with a tail takes 1 s; turns closer than the tube is thick build and warn; the anchors `.start`, `.end` and `.axis(t)` are on the tube. It is the group "coils" of `guide`. A flat wave, the side it starts on and a phase came a day's work later: `flat` keeps the tube in one plane, `towards:` gives the side a coil starts on or a wave swings to, and `phase:` adds degrees to the turn, so that three coils on one line are a rope and four waves from starts a little apart are a wavy lock, in four lines of script. Left out, the other three proposals: a path kept at a distance from another part (`on:`), as brushes already lay a stroke on the surface; `lock(...)` with its strands on top of the coil, only if hair in strands for `target display` becomes a goal, and with the BVH of the GPU view, since such a model is thousands of sweeps; copies scattered with a seed.

### A lock of hair, tried

On 2026-12-29 a session with Opus 5.6 tried to model one of the loose front locks of a reference picture with the language as it is, the coiled sweep included, and wrote down where the engine is weak. The shape came out (an arc at the root, waves, a flat ribbon of six strands with grooves, a thin tip), but its 228 points were computed by a program outside Barro. What the language cannot say, most limiting first: a lock as one thing (several strands on one path), a path that follows a surface (a lock went through the skull and nothing said so), copies that are moved, turned and varied (there is only `mirror_x`), a flat section for a sweep, and a wave in one plane or a phase for the coil. The cost: head and locks took 3.8 s for the four views at 256 px and 6.4 s to export at a 1 mm cell with one lock, 13 s and 34 s with five, 66 s and 226 s with twenty, which still do not cover the head; `eval` stayed under 80 ms. Grooves between strands need a cell under 0.4 of the distance between them. The depth of blends and the limit of 10 turns did not get in the way. The first of these, the wave and the phase are built since; the rest is for the owner.

The lock as one thing is `lock`, in the group "locks" of `guide`: `strands` side by side on one line, `width` from the first to the last as a profile like the radius (a small last value is the tip), a `radius` for each strand that defaults to what makes neighbours touch, `twist` to turn the ribbon over, and the `turns`, `amplitude`, `flat`, `towards` and `phase` of a coiled sweep for the whole lock. The strands lie across the line each of them follows, so the ribbon keeps its width round every bend of a wave; a coil has them along the line it goes around, a ringlet. It is one part and one node: a `Sweep` holds several chains (`Node::strands`), with no cone from one to the next, so the shader, the mesher and `inspect` did not change, and the lock is anchored along its middle. The lock that took 228 points computed outside is one line with four or five points. To pay for the cones, a sweep now keeps a box for every 8 of them and skips a group that is farther than the nearest cone so far: the field is the same to the last bit (a test compares it with one sweep for each strand, and the picture of a head with twenty locks is the same file), and that picture, 100 strands and four views at 512 px, went from 144 s to 45 s; at 256 px it takes 11 s. The page draws the same cones on the GPU without the boxes. 
The path that follows a surface is `on:`, for a `sweep` and a `lock`: wherever the centre of the tube, or of a strand of a lock, would be inside the shape named or nearer than `lift` (half the radius when left out, so the tube is half sunk and joins), it is moved out to that distance along the way the field of the shape grows, and where the line is clear of the shape it stays as given. It is done when the script is built, on the points of the line before its cones are chosen, so the field, the shader and the mesher did not change and the cost is in `eval` only: the head with twenty locks went from 6.5 ms to 11 ms. The twenty locks that sank into the skull lie on it with `on: head` added and nothing else changed. A cone cuts the corner where the line meets the shape, a few thousandths inside. A point deep in the shape goes out the nearest way, which may not be the side meant: the points are given near the surface.

Copies with variation are `copies`, for a `sweep` and a `lock`: the line is repeated about the axis through `around` (`axis`, up when left out), all the way round or over a fan of `spread` degrees with the line as written in its middle, and `vary` (0 to 1) with `seed` makes each copy its own: its place in the fan, a lean, its length, its thickness and width, the amplitude, the turns and the phase. It is done on the points of the line when the script is built: each copy is turned and varied, then kept out of the shape of `on`, then wound, with the side of `towards` turned with it, and all of them are the strands of one `Node::Sweep`, so the field, the shader and the mesher did not change and the boxes of the groups of cones keep the cost down. A head with eighteen locks of five strands is one line of script, 6 ms of `eval` and 17 s for the four views at 384 px. At most 64 copies and 384 strands in one part. It is the group "copies" of `guide`. It turns about one axis only: a row along a line (a mane down a neck) and copies scattered over a surface are not there, and neither are copies of a shape that is not a line.

The flat section is a band: a `sweep` with `width`, from edge to edge, where `radius` is half the thickness, with `towards`, `twist`, the coil, `on` and `copies` as a lock has them. It is a shape of its own in the field, `Node::Shell`: triangles with a radius at each corner, where the distance is that to the nearest point of the nearest triangle less the radius there. It is instruction 19, in `Program::run` and in `map` of the shader, with a box for every 8 triangles as a sweep has for its cones; since the radius changes from corner to corner the field can grow a little faster than a distance, and `stretch` takes the steepest edge. The language lays rows of two triangles along the line, a new row where an edge or the profile has turned 0.05 rad, at most 160, and three lanes across when the band lies on a shape, so that it bends around it. A first build, of tubes side by side, had faint lines on the face, a width of at most 20 radii and the cost of a lock of up to 64 strands; it is gone. A group of cones or of triangles whose box is farther than the band asked of `eval_near` now gives the distance to its box, which the renderer uses: a head with fourteen bands that lie on it (6822 triangles) draws its four views at 384 px in 21 s where it took 54 s, and the head with eighteen locks in 14 s where it took 17 s. Four bands draw at 512 px in 3.5 s. All the copies of a band are at most 24000 triangles.

The page showed no mesh for a model in loose pieces for half a minute: the viewer sent the mesh of a revision only after its measures, and `inspect` walks through every loose piece to see whether a thin stretch joins it, 3 to 6 s for each thin one (four bands apart are seven pieces on the grid of the page, 29 s, where their mesh takes 0.4 s). The mesh now goes out as soon as it is built and the measures follow; a revision that arrives while they are taken is meshed at once, and the measures of the one before are not shown unless a page goes back to it. The walk itself was made cheaper after that, with the same answers: it asks the field that is exact within two of its steps and cheaper beyond (`eval_near`), which leaves out the cones and the triangles far from the place, and the pieces are walked at once on the threads there are. `inspect` of those four bands went from 11.3 s to 1.0 s on the command line, of four tubes apart from 3.3 s to 0.6 s, of a head with twenty locks in loose strands from 16.8 s to 9.2 s, and a scene of spheres takes what it took. The reports of 38 scenes, the examples and the trials, five of them with pieces joined by a thin stretch, are the same to the last digit before and after.

A review of all of this before it went into `dev`, on 2026-12-29, changed two things and left two open. Changed: the measures of a revision are taken once (the page, which now gets the mesh first, asked for them and started a second run beside the mesher's; both wait for the same run now, and the measures of a revision that was overtaken are kept for a page that goes back to it), and `inspect` no longer reads past the end of its pieces for a mesh with no solid. Open, and to close before a release:

- **The exact view hung the GPU on a head of hair; closed the same day.** The example of the group "copies", a head with 18 locks of 5 strands, opened in the viewer with Exact, drew nothing and lost the device (`DXGI_ERROR_DEVICE_HUNG`, Chromium on an RTX 3050 Laptop); the browser then gave no WebGPU adapter to any page until it was restarted. The shader walked every cone and triangle for every step of every ray. It now has the boxes the CPU has: the bytecode lists the box of every group of 8 cones or triangles after the triangles, a sweep and a shell carry where theirs start (the thirteenth number of the instruction), and `map` skips a group whose box is farther than the nearest so far and takes the distance to a box that is farther than matters, as `Program::run` does. The same head then drew in the exact view, on the weaker GPU of the same machine (Intel Xe, an Edge without a window, since the first browser still had no WebGPU), the same shape as its mesh. Not measured: how long a picture takes, and how many locks it takes to hang it again.
- **Exact against Mesh for a band** (instruction 19) was compared after that, in the same Edge: a waving band, a ribbon that turns over, a coil and a twisted lock are the same shapes in both. The exact view of the ribbon that turns over shows its triangles as facets in the shading, which the mesh of the page is too coarse to show: the band is flat triangles, and a twist of 180 degrees over a short ribbon turns visibly from one row to the next.

Smaller, as they are: with an even `copies` and a `spread` no copy is on the line as written, which is the middle of the fan and where the anchors are, and `vary` moves the first copy as well; `twist` has no upper limit while a band has at most 160 rows; a stray `flat` or `phase` on a lock is reported as shaping a coiled `sweep`.

Four defects it met that do not depend on hair were fixed the same day:

- the error for more than 10 `turns` sent the agent to chain two coils by `.end`, which leaves a step, since `.end` is on the tube and the second coil begins its turn again; it no longer does;
- an export said `watertight` for a mesh in loose pieces, each closed: `Report::pieces` counts the solids of the file (a cavity is not one) and the command line and the `export` tool add "in N separate pieces" and what causes it;
- `inspect` told the agent to move closer the fragments its own mesh had broken off a thin end. For each loose piece it now walks through the inside of the model, in steps of an eighth of a cell, and when the walk reaches the main piece the fragment is `thin_link` in the report, leaves the issue and goes into a note that says the part is thinner than a cell there. The walk never crosses a gap: a point of its lattice that is outside the model stands for the model within a step of it, found by going down the field, and two places are joined only when the model does not stop between them, so a stretch thinner than the steps is followed and two pieces a hair apart stay two. The distance of a loose piece is no longer between samples of the two, which on the lock said 0.128 for a fragment 0.022 from the model: after the samples, every vertex of each that can be closer is compared. On the lock all 8 fragments are told so, and `inspect` takes 6 s where it took 3.8 s;
- the guide of the brushes listed `flatten` among those that take a stroke; it is a dab only, and the texts and its error say so.

### A model made elsewhere

Built on the branch `claude/reference-3d-6e2278` on 2026-12-30, not merged: a mesh made in another program is read into a scene as something to build on. It is the group "meshes" of `guide`.

- **In the language:** `body = mesh("body.stl", height: 1.7)`, with `up`, `turn`, `at` and `detail`. The owner chose the language over a tool of its own, STL, OBJ and GLB, up to 4 meshes a scene, and export with the model only when asked. The name is `mesh` and not `reference`, which is already the tool for pictures. A text between quotes is new in the grammar and only names that file.
- **What it is inside:** the triangles are read (`crates/barro-mesh/src/import.rs`), welded, put at the size and the way up asked for, and the distance to them is sampled once on a grid of `detail` cells (128, 32 to 256, 8 million samples at most), exact only near the surface; the sign comes from the winding number, so a scan with holes, a mesh facing in and shells that overlap have an inside. The grid is a shape of the graph (`Node::Grid`, instruction 22), read between its samples by the interpreter and by the shader, to which the samples go in 16 bits. What it reads between samples can be off by 0.87 of a cell, which goes into `moved` with what the brushes move.
- **In the scene:** a part whose shape is a mesh, and that the model is not made of, is a reference: never a root, drawn in grey in every mode by the renders and by the viewer (Exact and Mesh, compared in a browser), left out of what `inspect` measures and of what `export` writes. `view` has `mesh: false` and `export` has `with_mesh: true` (`--no-mesh` and `--with-mesh` in the command line). Its anchors work, and `on:` of a `sweep`, a band and a `lock` takes it. Without `at` it stands on the ground, as the figures made here do. An STL is taken with Z up and the others with Y up.
- **Who reads the file:** not the engine. `barro_lang::Meshes` is given by whoever runs it; `barro_mesh::library::Library` reads from the folder of the scene (the output folder, for the server) or a whole path, keeps the 8 fields used last in memory by file and placement (96 MB of them, and always the last 4), reads again when the file changed and says so once. Nothing is kept on disk.
- **A piece that fits:** `offset(shape, by:)` and `keep(shape, inside:)` (instructions 23 and 24). `carve(keep(offset(body, by: 0.04), inside: chest), offset(body, by: 0.005), k: 0)` is a shirt; what comes from a mesh becomes the part that is being defined, in clay. A mesh can be moved by 0.8 of the margin of its grid, about a tenth of its longest side.
- **Measured against it:** `inspect` has `fit`: how deep the model goes into the meshes, or the smallest gap, where, and the precision of both (0.87 of a cell). Going in by more than the precision is the first thing to fix. The 96 vertices of the check mesh nearest the mesh are put on the surface of the model before they are measured.
- **Checked by hand** (release build, 4 cores): the figure of `examples/` written as an STL of 100,000 triangles and read back at 1.7 tall takes 0.8 s the first time; 377,000 triangles took 2 to 3 s and 3.4 million 7 to 10 s. A shirt with a gap of 0.008 units, 60 mm tall: `inspect` says 0.998 mm where 0.998 was asked, no intrusion, and the shirt alone exports closed. A tooth cut against an arch of 60 mm read at `detail: 256` with a gap of 0.2: 0.218 mm measured where 0.218 was asked, exported closed; the precision there is 0.26 mm, since a whole arch in 256 cells has cells of 0.27 mm.
- **Not built:** a cache on disk; two meshes of one file set that keep their places and their scale to each other (each is centred and sized on its own: a `like: body` would do it); no evaluation round was run with it.
- **Fixed after the owner tried it with real character files** (GLBs of 100 and 697 thousand triangles, one written by Blender), the same day:
  - *Mesh in the viewer.* The preview meshed the model and the meshes it was built on as one field on one grid, so a shirt 0.016 thick and 0.004 off a body shared its cells with the body and came out riddled with holes, and the body got the cells of the whole scene. They are now meshed apart and put together (`shown_mesh` in `crates/barro-viewer/src/lib.rs`): the model on a grid of its own size, the meshes at the cells they were read on (up to twice the preview resolution), kept from one revision to the next. Compared in a browser on that scene, in colour and in clay: Exact and Mesh draw the same, without a hole.
  - *Sculpting the mesh is a use, and reads as one.* A mesh the model is made of (`figure = inflate(body, ...)`, a `blend`, `carve(body, ...)`, `keep(body, inside:)`, `mirror_x`, a deformation, a brush, `noise`, `hollow`, `flat_base`) is a part like any other: its own name and colour, in clay, drawn once, measured and exported without `with_mesh`. `Node::made_of` says which grids a shape is made of; a mesh that is not among those of the model stays a reference, painted with the part for references only where it is shown. `offset`, the cutter of `carve`, the `inside` of `keep`, `on:` and anchors leave it a reference. The texts say what is lost: detail under a cell, and the triangles, UVs, materials and rig of the file.
  - *A damaged GLB is an error.* The count and the offsets of an accessor are checked against the buffer, with arithmetic that cannot wrap, before any room is made; a node reached twice (held by two nodes, or by itself) stops the walk, and a long chain of nodes is no longer refused at 64; vertices are capped as triangles are. Triangle strips and fans are read; a file of points and lines only says so; an extension of a buffer view is named, not called meshopt. A binary STL is known by its count, so one whose header starts with `solid`, or with bytes after its last triangle, is read.
  - *A mesh with a hole.* The distance was the one to the nearest triangle with the sign of the winding number, so across a hole the value jumped from far outside to far inside in one cell: not a distance, and `fit` read the depth of a piece just through the hole as the way to the nearest wall. Every grid edge where the sign changes with no triangle near (the two values add up to more than the cell) is now a point of the cap, found by halving on the winding number, and no sample keeps a distance larger than the one to the nearest of those points (`close` in `import.rs`). On a box without its bottom: no jump between any two places, safe steps never cross the cap, and a plug 0.05 through the hole reads 0.05. The inside is where the winding number is over a half either way, so a closed shell that faces in beside ones that face out is solid too, and one that faces in inside one that faces out is still a hollow; the mesh is no longer turned as a whole by its volume.
- **A first batch of what that review left open, closed on 2026-12-30:**
  - *The millimetres can come from the mesh.* `mesh("body.glb", height: 1.7, mm: 1700)` says how tall the thing really is. The scene then has one size, `mm` over the height of the mesh here for each unit (`Revision::mm_per_unit`), and `inspect` and `export` take it and need no height: a shirt on that body is measured and written at the size of the body, where `--height 300` on the shirt made the body 1.35 m. Two meshes that disagree by more than a thousandth are an error at the second; a height given as well that is not the one this makes, within half a percent, is an error that says both and to leave it out. Tried by hand on the figure of `examples/` read back at 1.7 with `mm: 1700`: 1000 mm per unit, the gap of 0.004 reads 4 mm, the shirt exports 236.6 mm tall with no height given, and `--height 300` is refused.
  - *The viewer sends a grid once.* The frame of a program names each grid (the id of its samples, which `Field` already had, and its blocks) and no longer carries the samples; the page asks `/grid/<id>` for one it does not have and keeps the last 8, and the samples stay on the GPU while the next program is on the same meshes. The shader did not change. Seen in a browser: Exact and Mesh draw the same, a second eval that changes only the shirt asks for nothing, `turn: 40` asks for one new grid, and going back to revision 1 draws from the grid the page kept.
  - *Memory of the grids.* The reader of the files drops the field asked for longest ago, not the one read first, and keeps 8 fields or 96 MB, always the last 4. The newest revision keeps its grids and the ones before it keep theirs while they add up to 64 MB (`KEPT_GRIDS`, `affordable` in `barro-core`); an older one lets go of its shapes and keeps its scene, and the viewer drops it by the same rule. `Engine::restored` builds it again for `history` with `diff`, which reads its file again: a file that is gone is an error that says to put it back, a file that changed refuses the comparison, and `revert` builds on the file as it is now with a warning. This is the path-and-placement bound the review asked for, with the last few changes of a mesh still instant. The preview of the meshes no longer holds their grids either.
  - *A sculpted mesh that is only built on.* Still not shown, like any part that is only used; a warning now names it and says how to join it: `blend(figure, shirt, k: 0)`.
- **A piece of a mesh read in finer cells, on 2026-12-31.** `mesh("body.glb", height: 1.7, only: zone)` keeps only the box around the shape `zone`, and `detail` is then the cells along that box: on a body of 1.7 a hand read alone has cells of 1.4 mm, where the whole body has 13 at the default `detail` and 7 at 256. The distances and the side are still looked for in the whole mesh (`to_field` in `import.rs`), and `height`, `mm`, `up`, `turn` and `at` still mean the whole mesh, so the piece is in its place at the same size and the same file is read whole and in part in one scene. The grid goes an eighth of the box past it and the mesh ends flat where it crosses the end of the grid (`Field::cut`): no wall on the box, a lid a little past it, and `offset` up to a tenth of the box. Read the same way as the whole, the piece stands for it in the shape of `only`, and a tenth of its size around it, in what is shown and measured (a `carve` of the whole by that shape moved out, in `build.rs`), and `fit` gives the precision of the grid that decides where it measures. A shape with no size, a box that misses the mesh and one with no surface in it are errors. Tried on the body of the review: a glove of 3 mm on the hand has four fingers and a thumb, where on the whole body at `detail: 256` it was a mitten. Left: a box of the size of a cube spends its 8 million samples at about 150 cells a side, not 256, as an eighth of room on every side is kept, and a warning says so; the anchors of the piece are those of the cut piece; the file is read and its triangles sorted once for each way it is asked for.
- **The path of a mesh, on 2026-12-31.** Decided by the owner: a mesh is not confined to a folder, and is only read from a file of this machine, of a kind that is read. `allowed` in `library.rs`, the one way in for the command line, `eval`, and a revision that `history` builds again, refuses a path of the network or of a device (`\\server\share`, `//server/share`, `\\?\`, `\\.\`), an address with a scheme, a name whose folder (the one of the scene, or the one the program runs in) is one of those, and a name that does not end in `.stl`, `.obj` or `.glb`, by the text of the path alone: before `is_file` or `metadata`, which on Windows already go to the other machine. The viewer reads no file. Left: a drive letter mapped to a share and a link or junction that leads to one look like a disk and are read; the pictures of `reference` and the scenes of `grade` take paths the same way and were not touched.
- **A thin wall in the mesh of the viewer, on 2026-12-31.** The preview meshed every model at 112 cells along its longest side, so the glove of 3 mm on the hand, 18 cm long, had walls of 1.7 cells: both sides of the wall cross the same cells and Surface Nets leaves holes (45 of them, counted as handles of the surface; none from 2.5 cells on). Exact, `view` and the export were right. The preview now measures the walls on its first mesh (`model_mesh` and `thin_wall` in `crates/barro-viewer/src/lib.rs`): rays go straight in from 6000 of its vertices, put back on the surface first, and stop at two cells; the thickness a fiftieth of the surface is under is the wall, so that the tip of a horn does not count. Under two cells, the model is meshed again with three cells in that wall, at most three times finer, 500,000 triangles by what the first mesh had, and 1.5 s by what the first mesh took. When that does not reach two cells the first mesh is kept, the `mesh` message says the wall and the cell (`coarse`), and the page says under the toolbar, while the mesh is what is looked at, that the mesh is coarser than the model and where the model is shown as it is. The grading page gets the same mesh, without the words. Measured on the release build (the `mesh` message, model and the meshes it is built on): the glove went from 180 ms and 180,756 triangles to 410 ms and 393,852, without a hole; the fish of `examples/`, whose fins are 1.8 cells, from 40 ms and 25,800 to 95 to 125 ms and 73,828; the other fifteen examples and the shirt have the same triangles and the same time within what two runs differ by (two spheres 19 to 40 ms before and 23 to 38 after, the mouse 213 to 250 and 230 to 260, the wizard 832 to 980 and 793 to 1076, the girl 3105 to 3407 and 2297 to 3050): the rays take 1 to 25 ms. Left: a wall so thin that the first mesh has none of it is not measured; a thin piece that is under a fiftieth of the surface of its model is not seen; the time ceiling makes the choice depend on the machine for a heavy model; `inspect` in the page still meshes at 96 cells.
- **The mesh a model was built on, on the grading page, on 2026-12-31.** `/grade` drew the model alone, so a shirt was graded without the body under it. It now draws the meshes the scene of a model read, in grey with the model, as the viewer does: `/grade/sdf/<sheet>/<model>` is the model with them (`Revision::shown`), whose frame names their grids, and the page asks `/grid/<id>` for each once, as the viewer page does; the mesh for a page without a GPU already had them and now has its clay colours drawn. The sheet says which models have one and where the model itself is (`reference` and `box`), and the page looks at the model, not at the whole: a glove on a body of 1.7 fills its card. "Reference mesh" in the toolbar, for the whole sheet and only there when a model has one, leaves the meshes out: the exact picture takes the program of the model alone (`/grade/alone/<sheet>/<model>`, asked for when first wanted) and the mesh stops at the triangles of the model, which come first in its frame and are counted in a word at its end (`own`, only in a frame with the clay block). It is a way of looking: nothing of it is in what the page sends, and a sheet with no mesh gets the same frames and the same page as before. The canvases of a page share the samples of a set of grids on the GPU (`holdSamples` in `sdf.js`), so twelve shirts on one body hold the body once. The meshes of a model given to `grade` as a `file` are read from the folder of that file, as the command line reads them, where they were read from the output folder whatever the file; one given as a `script` has no folder and reads them from the output folder, as `eval` does. Checked through the real server over stdio in a browser with WebGPU, on a sheet with the shirt of the review twice, the glove and the mouse: Exact and Mesh draw body and piece, the glove without a hole, the three grids were asked for once each, hiding and showing again asked for nothing but the three programs alone, and a grade sent with the meshes hidden arrived as it does. Left: the path a page without a GPU takes when it loads was not run in a browser (the mesh it draws is the one of Surface: Mesh); the page keeps the samples of 8 grids, so a sheet on more meshes than that asks the browser's cache again; the page says nothing when a mesh is coarser than its model.
- **Noticed with the first batch and left:** an export larger than the 2000 mm that `height_mm` allows is not refused when the size comes from `mm`; the reader of the files can hold a second copy of a grid that an old revision still holds, after it dropped and read it again, within the bounds above; a revision that was built again is not kept, so comparing with it twice reads its file twice.
- **Known:** the preview of a mesh that was read can still be up to twice coarser than Exact when it was read at a `detail` over twice the preview resolution. A whole body at `detail: 128` has cells of about 1.3% of its height: a gap finer than that is cut where the grid says the surface is, not where the file does.

### Smaller things noticed on the way

- The viewer's shader takes a few seconds to compile on the first load of the page; the mesh shows until then.
- In the exact view the floor grid is always drawn behind the model, also when the camera looks from below.
- No rotation of parts; an operation for it is not in any phase.
- Sonnet stops after about two evals even with the skill asking for rounds of detail, and then lists defects it could have fixed. The instructions, the skill and the first clean `inspect` now ask for a review of the shape before export, `export` warns when nobody looked at the revision in the file, and the skill has recipes for fingers, hind legs and faces. The first rounds with it (`review-sonnet`, `review-opus`) iterate and sculpt more. The grades below do not show a better shape for Sonnet, and for Opus the gain is within the noise.

### The last of the sculpting tools

Written on 2027-01-01, on `dev` after 0.4.0. None was asked of an agent yet: no round has used them.

- **A relief with a pattern.** `noise` takes `pattern:` (`cells`, `bumps`, `stripes`, `scales`) and, for the last two, `along:`. Each is a function of the point in space, written once in `ops::relief` and once in `relief` of the shader from the same hash, so a plate is cut by the surface where it passes: even on a rounded mass, uneven in size, stretched where the surface turns away from `along`. `amp` is a third of `scale` at most and a negative one turns the pattern inside out. Exact and mesh were compared in a browser for the four. What is left: whether an agent reaches for them and whether a person likes what comes out (a turtle and a dragon are the requests that asked for it), and a warning in `inspect` for a relief too low to print.
- **`smooth`** (written, measured and removed: see below). Near a point or along a line, the field is its average over seven points a step apart, so a hard junction is rounded, a groove is filled and a lump lowered. The program runs the instructions under it again at the six other points, only where the point is within the reach of the smooth and near the surface: `Op::Smooth` and `Op::Smoothed` around them, a jump back in `Program::run` and in `map` of the shader. Four one over another at most (`MAX_SMOOTHS`), `both_sides` being two. A view of a head with two of them took three times as long to draw on the CPU; the viewer was not measured in frames per second. It eats what is thinner than its step.
- **`hook` was not written.** Its plan asked for a comparison first: a tuft pulled out of a head by six `grab` in a row came out ringed and blunt, in six lines and with warnings, where a short `sweep` that narrows, joined with a wide `k`, gives a clean tip in two. The skill now says so. The comparison found that the box of a shape grew with every `grab` of a row of them, so that the views drew the model small: fixed.
- **What a `smooth` costs, measured on 2027-01-01** on the dragon of `eval-runs/sculpt-opus56-b` (59 parts), with wide smooths that reach over each other, the worst case: none, one (`r: 0.3` at the neck), two (and `r: 0.5` at the middle of the torso), four (and one at each shoulder).

  | Smooths | Four views on the CPU | Export at 60 mm | Exact picture in the viewer (604 by 722, RTX 3050) |
  | --- | --- | --- | --- |
  | 0 | 19 s | 9 s | 0.9 s |
  | 1 | 31 s | 12 s | 1.5 s |
  | 2 | 71 s | 27 s | 4.5 s |
  | 4 | 155 s | 70 s | none: the GPU device hung (`DXGI_ERROR_DEVICE_HUNG`) and the page stayed on the mesh, which took 33 s to make |

  Where two reach the same place the shape under them runs 49 times, and 2401 times under four: the cost multiplies, it does not add. Four one over another is more than the viewer can draw; the limit of `MAX_SMOOTHS` is too high as it is, or smooths that meet have to stop multiplying. Not changed yet.
- **`smooth` against changing the numbers of the scene, graded blind by the owner on 2027-01-01.** Three scenes with a defect put there (a snout joined with a hard line, a mouth drawn too sharp, a lump where a hand meets the arm), each fixed twice: with `smooth`, and by the numbers alone (a wider `k`, a wider and shallower stroke, a smaller ball). Grades from 1 to 5, the two fixes unnamed and in an order that changed from row to row:

  | Defect | With `smooth` | By the numbers |
  | --- | --- | --- |
  | snout | 1 ("no change to be seen") | 5 |
  | mouth | 4 | 5 |
  | wrist | 2 ("fixed little, the defect still shows") | 5 |

  The numbers won all three. An average over seven points a step apart, with the step held to half the reach, is a weak filter: it softens a groove and hardly moves a junction or a lump. Not tried: a mesh read from a file, where there is no number to change.
- **`smooth` was taken out the same day**, for the two measures above: weak where it was asked to work, and a cost that multiplies. What is left of that work is the relief with a pattern and the box of a row of grabs. The place where it has no rival, a mesh read from a file with nothing to change by a number, was not tried; it would want a stronger filter than this one, written with that case at hand.
- `capsule_never_changes_faster_than_distance` failed once in a run of the whole workspace, inside the sampler of `proptest`, and passed alone and in the next whole run. Not looked into.

## Agent evaluation so far

### The cut instructions

Found on 2026-12-15 by an outside review of the project. Claude Code cuts the instructions of an MCP server at 4096 characters. Every round up to `review-opus` ran like that:

| Rounds | Length | Lost |
| --- | --- | --- |
| `detail`, `phase2-opus` | 4886 | the last rules of the scene and the example |
| `phase3` to `phase3-opus` | 6645 to 7454 | most of the text on brushes, the anchors, the scene and the example |
| `review-sonnet`, `review-opus` | 7713 | the same, partly made up for by the recipes of the skill |

The scripts show it: the four `phase3` rounds have no anchor at all, against 0.22 (Sonnet) and 0.54 (Opus) per line on phase 2. So the comparisons between engines below also compare a nearly whole manual with half of one, and "Sonnet barely sculpts" describes an agent that was not told how. The reference is now split between the instructions and the description of `eval`, a test keeps both inside the limit, and `session.jsonl` keeps what each call was given.

Also from that review, not done yet: the proportion tables and recipes of the skill are copied number by number, and the table of the quadruped gives a thin, long-necked dog; nobody in 50 sessions asked for a silhouette, a curvature view or a single part; the recipes cover three of the five requests used, so requests 6 to 24 are the cleaner test.

### Rounds on the old setup

Every round ran requests 1 to 5 of `eval/requests.txt` (mushroom, fish, sitting cat, standing dog, open hand), one session per request, 60 mm tall, with `--skill`. The folders are in `eval-runs/`, which git ignores: the numbers below are the record.

| Round | Model | Engine | Scripts without error | Evals per session | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `detail` | Sonnet | phase 2 (`9f6ea6a`) | 12 of 12 | 2.4 | 1906 | 0.15 |
| `phase3` | Sonnet | phase 3 (`4c86df4`) | 12 of 13 | 2.6 | 2014 | 0.18 |
| `phase3-brushes` | Sonnet | phase 3 with the brush guidance, before the widening | 14 of 17 | 3.4 | 2522 | 0.18 |
| `phase3-widen` | Sonnet | phase 3 (`d70b632`) | 11 of 11 | 2.2 | 1734 | 0.18 |
| `phase2-opus` | Opus | phase 2 (`9f6ea6a`) | 28 of 30 | 6.0 | 4957 | 0.51 |
| `phase3-opus` | Opus | phase 3 (`d70b632`) | 22 of 22 | 4.4 | 4375 | 0.49 |

Every session of every round exported its model.

**These rounds were not isolated.** The sessions also read the personal instructions, the memory and the `AGENTS.md` of the machine that ran them; two Opus sessions tried to open a work card and took five minutes to their first eval. The prompt also asked what was left to improve, which invites stopping with known defects. Both are fixed in `eval/run.py`, so new rounds start a new series: run a new baseline instead of comparing with this table.

What the rounds say:

- **The model that drives matters more than the engine.** Opus iterates two to three times as much as Sonnet and its models are clearly better, on either engine.
- **Sculpting did not raise the shape, it shortened the work, and the shorter work was graded lower.** With Opus on phase 3 the hand took 19 parts instead of 34 and the dog 3 evals instead of 11, with no failed script.
- **Sonnet barely sculpts.** Over three rounds on phase 3 it used a brush in four of fifteen models, and `bend` in three. Opus used brushes in four of five (`crease` and `inflate`; never `pinch`, `bend` or `noise`).
- **Errors found while writing the recipes of the skill, and fixed:** a stroke that started in an earlier groove was refused as not reaching the surface, and `mirror_x` warned about a groove on a part that its copy does not touch.
- **Errors that the rounds found and that are fixed:** a negative `by` now answers with the value to write; a brush deeper than 0.4 of its radius is widened with a warning instead of refused. No round has exercised the widening yet.
- **Five requests, one session each, is a small sample.** Differences of one model between rounds (a fish that came out flat, a cat without a tail) are within what two runs of the same setup differ by.

The four comparable rounds (`detail`, `phase3-widen`, `phase2-opus`, `phase3-opus`) are drawn side by side in the [README](../README.md#rounds-compared); `python eval/compare.py` makes the sheets.

### Isolated rounds

A new series, not comparable with the table above: isolated sessions, the prompt without "what is left to improve", and the review of the shape in the instructions, the skill and the tools. Same five requests, 60 mm, `--skill`. The `review` rounds ran on `acff645`, with the instructions cut; the `manual` rounds on the next change, the first ones where the whole language reached the agent (no `truncated` in the client's log).

| Round | Model | Scripts without error | Evals per session | Lines of the final script | Models with a brush | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `review-sonnet` | Sonnet | 16 of 17 | 3.4 | 18.2 | 4 of 5 | 2666 | 0.09 |
| `review-opus` | Opus | 29 of 29 | 5.8 | 30.8 | 4 of 5 | 5542 | 0.30 |
| `manual-sonnet` | Sonnet | 10 of 10 | 2.0 | 17.6 | 4 of 5 | 2028 | 0.07 |
| `manual-opus` | Opus | 24 of 25 | 5.0 | 28.8 | 4 of 5 | 4799 | 0.27 |

For reference, on the old setup Sonnet (`phase3-widen`) sent 2.2 evals and wrote 14.8 lines with a brush in 2 of 5 models, and Opus (`phase3-opus`) sent 4.4 and wrote 19.8 with a brush in 4 of 5. Isolation, prompt and instructions changed together, so the rounds do not say which one did it.

- **The recipes are used.** Hind legs with a hock, mouths, toes, knuckles and nails showed up in both rounds.
- **The review asked by `inspect` changes little.** It appeared in eight of ten sessions and only one (the mushroom of Sonnet) evaluated anything after it. Most of the gain seems to come from the instructions and the skill.
- **The warning of `export` works, late.** The one session that got it looked at the model after exporting. Opus looked at the last revision before exporting in every session.

### Grades

Graded blind by the owner of the project on 2026-12-15 (`eval-runs/grades-1`), 1 to 5, five requests per round. Some of the new models had been described to the grader before.

| Round | Shape | Smoothness | Shape by request (mushroom, fish, cat, dog, hand) |
| --- | --- | --- | --- |
| `phase3-widen` (Sonnet, before the review) | 2.40 | 2.60 | 2, 2, 4, 2, 2 |
| `review-sonnet` | 2.20 | 2.60 | 2, 3, 2, 2, 2 |
| `phase3-opus` (Opus, before the review) | 3.20 | 3.00 | 4, 4, 3, 2, 3 |
| `review-opus` | 3.60 | 3.60 | 2.5, 3, 4.5, 4, 4 |

- **Opus is graded about 1.1 above Sonnet** (3.4 against 2.3 over both setups), higher or equal in nine of ten pairs.
- **More evals and more detail did not raise the shape of Sonnet** (-0.2).
- **For Opus the mean rose 0.4, but one request moves by up to 2 points either way** (from -1.5 on the mushroom to +2 on the dog). With that spread five requests cannot show a difference of 0.5, and twenty with one session each would only just hint at it.

A second sheet (`eval-runs/grades-2`, same day) put the two engines side by side, with the rounds of the old setup:

| Round | Shape | Smoothness | Shape by request (mushroom, fish, cat, dog, hand) |
| --- | --- | --- | --- |
| `detail` (Sonnet, phase 2) | 2.30 | 2.70 | 2, 2, 3.5, 2, 2 |
| `phase3-widen` (Sonnet, phase 3) | 2.30 | 2.40 | 2, 2, 3.5, 2, 2 |
| `phase2-opus` | 3.90 | 3.90 | 4, 3.5, 4, 3.5, 4.5 |
| `phase3-opus` | 3.40 | 3.50 | 4, 4, 4, 2, 3 |

- **Phase 3 did not raise the grade with either model.** For Sonnet every request got the same shape grade on both engines. For Opus the loss is all in the dog and the hand (-1.5 each), the two requests where it did far less work on phase 3 (3 evals instead of 11, 19 lines instead of 34).
- **Repeated grades agreed on this sheet.** Ten models were on both sheets: eight got the same shape grade and the mean difference was 0.15. The third sheet did not repeat that.
- **With the review, Opus recovered the dog and the hand** (4 and 4 in `review-opus`), which puts that round at 3.6, about the level of phase 2 (3.9, on another setup and another sheet).

A third sheet (`eval-runs/grades-3`, same day) measured the delivery of the whole language:

| Round | Shape | Smoothness | Shape by request (mushroom, fish, cat, dog, hand) |
| --- | --- | --- | --- |
| `review-sonnet` (instructions cut) | 2.20 | 2.40 | 2, 2, 2, 3, 2 |
| `manual-sonnet` (whole) | 2.40 | 2.40 | 3, 3, 3, 2, 1 |
| `review-opus` (instructions cut) | 3.40 | 3.40 | 4, 3.5, 3.5, 2, 4 |
| `manual-opus` (whole) | 3.40 | 3.20 | 4, 3, 3, 3, 4 |

- **The whole language did not raise the grade** (+0.2 for Sonnet, 0.0 for Opus, with a standard error of 0.5 and 0.3). Anchors went up (0.32 to 0.52 a line with Sonnet, 0.79 to 0.90 with Opus), the shapes did not. The cut was a real defect, but not what held the shape back.
- **The same picture can get another grade.** Ten models had been on the first sheet: their shape grade moved by 0.7 on average, and the dog of `review-opus` went from 4 to 2. Do not read anything into one request, including what is said above about the dog and the hand.
- **What holds over the three sheets is the model:** Sonnet stays between 2.2 and 2.4 and Opus between 3.2 and 3.9, whatever was changed in the engine, the instructions or the delivery.

#### Cartoon as the target

Decided on 2026-12-15: the figures aim at a cartoon style, and realism is left for later tests. The skill now opens with the style, has new proportions (big head, short thick limbs) and recipes in that style: a sitting bear cub, a standing lamb, fins. The old table of the quadruped, which gave a thin long-necked dog, is gone; the human table, the finger and the hind leg stay under "Realistic, only when asked". The server's instructions name the style too, for agents without the skill.

The recipes are subjects outside `eval/requests.txt`, but the table of four-legged animals and the notes on fish, mushrooms and hands speak to requests 1 to 5: read a gain there with that in mind.

The test is `eval/requests-cartoon.txt`, chosen for what each subject asks of the engine: a mouse and a rabbit (round and soft), a fish (round and firm, detail, thin shapes) and a mushroom (cuts and a cylinder). From the second cartoon round on, also an open hand, the same request as in `eval/requests.txt`. When all of them pass, the next one is a mud monster. Working bar for passing, on the scale of `eval/rubric.md`: 4 or more in shape and in finish from the person who grades.

First cartoon round, 2026-12-17: requests 1 to 4 of that list, 60 mm, `--skill`, isolated, one session each. `before` is `e1b88b9` with its own skill, `cartoon` is `e05f850`. Nothing was cut in the client's log.

| Round | Model | Scripts without error | Evals per session | Lines per scene | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `before-sonnet` | Sonnet | 8 of 8 | 2.0 | 16.0 | 1709 | 0.06 |
| `cartoon-sonnet` | Sonnet | 8 of 8 | 2.0 | 13.5 | 1861 | 0.07 |
| `before-opus` | Opus | 20 of 20 | 5.0 | 25.8 | 4317 | 0.26 |
| `cartoon-opus` | Opus | 13 of 13 | 3.2 | 18.8 | 2846 | 0.18 |

Graded blind with `eval/rubric.md` by the person (`eval-runs/grades-4`) and by a fresh session of Fable 5.2 (`eval-runs/judge-4`); by decision of the person both weigh the same. Shape / finish, mean of the two:

| Request | `before-sonnet` | `cartoon-sonnet` | `before-opus` | `cartoon-opus` |
| --- | --- | --- | --- | --- |
| mouse | 3.25 / 3.75 | 3.5 / 3.25 | 3.25 / 3.0 | 3.5 / 3.25 |
| rabbit | 2.5 / 2.5 | 3.5 / 3.0 | 3.0 / 2.5 | 4.25 / 3.25 |
| fish | 3.0 / 2.5 | 3.75 / 2.5 | 4.0 / 3.0 | 3.75 / 3.0 |
| mushroom | 3.5 / 3.75 | 3.0 / 3.75 | 4.5 / 4.25 | 4.25 / 3.25 |
| mean | 3.06 / 3.12 | 3.44 / 3.12 | 3.69 / 3.19 | 3.94 / 3.19 |

- **No request passes** (4 in both). The rabbit and the mushroom of `cartoon-opus` pass in shape; every one fails in finish.
- **Shape went up a little, finish did not move.** Shape: +0.38 with Sonnet and +0.25 with Opus, inside the noise (standard error about 0.35); the rabbit gained 1 or more with both. Finish: 0.0 with both.
- **The two graders agree less than before** (correlation 0.30 in shape, 0.14 in finish, mean difference 0.7). The range is narrower and there are only 16 models.
- **The finish is the engine's, not the agent's.** The person's notes name the same thing on mice and rabbits: an outline where the ear meets the head, arms that melt into the body. Setting `k: 0` on those two joins of a mouse, with nothing else changed, removes both (`eval-runs/cartoon-study/junction.png`). `smin` swells the surface by up to `k / 4` wherever two parts run side by side, and its band ends in a visible line. A closer look, below, found that half of it was the shading of the pictures.
- **Also from the notes:** gill grooves that run into the fin (all fish), eyes that stick out or sink, and details nobody asked for (a face on the mushroom).

#### The join and the shading, fixed after that round

Tried on the 16 scenes of the round, with no new session (`eval-runs/joint`, old and new engine side by side):

- **The outline around the ears was mostly the shading.** The contact shadow only looked along the normal, which darkens both sides of a fillet and leaves its middle light: a ring around every join, in every picture the graders and the agents have seen so far. Without it, the same shape has no ring. `openness` now looks to six sides (`barro-render` and `sdf.wgsl`). Finish grades given before this are not comparable with later ones.
- **The melted arms were the shape.** `smin` is now cubic: it swells by `k / 6` at most instead of `k / 4`, and the curvature is continuous where the fillet ends. Arms and haunches keep their outline with the same `k`.
- **Joining only where parts cross at an angle was tried and dropped.** It scaled `k` by the angle between the two surfaces. It separated the arms a little more, but left lines across bodies that bend, because the direction of a `sweep` jumps from one segment to the next.
- Views take 1.2 to 1.25 times as long on the scenes timed.
- **A join can now be soft in one place and dry elsewhere:** `blend(body, mirror_x(arm), k: 0.07, at: arm.start, r: 0.2)`. Whole up to half of `r`, gone at `r`; with a mirrored pair both sides get it. A new instruction (17) in the program and in the shader.
- Views had stray background dots along junctions, in the old engine too: rays that graze the surface ran out of steps and counted as misses. They count as hits now.
- The other defects the graders named were the agent's, so they went into the skill: where the centre of an eye goes, the rim around the hollow of an ear, a gap between a gill and the fin, nothing nobody asked for. Tried by hand on a mouse and a fish of the round (`eval-runs/joint/local.png`); **no agent has used any of it yet**.
- The viewer takes about 5 s to show Exact the first time (the GPU driver compiles the shader), and shows the mesh meanwhile. Same as before these changes.

#### The second cartoon round, with the local join (`49e4af5`)

`--requests eval/requests-cartoon.txt --only 1-5`, with the skill; the first one with the open hand.

| Round | Model | Scripts without error | Evals per session | Lines per scene | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `spot-sonnet` | Sonnet | 9 of 11 | 2.2 | 12.2 | 1995 | 0.07 |
| `spot-opus` | Opus | 20 of 20 | 4.0 | 18.2 | 3239 | 0.21 |

- All ten sessions exported. Both models used `at:` and `r:` without trouble for the arms of the mouse and the rabbit, the way the skill shows it; Opus also for a thumb and Sonnet for a fin.
- Both errors are from one fish: `.start` asked of an ellipsoid, which has none, and then a part of the script that had failed. The manual only shows `at: arm.start`; it could also show an anchor for a part that is not a limb.

Graded blind by a fresh Fable session (`eval-runs/judge-5`). The person chose not to grade this round; their impression is that the figures improved by 0.5 to 1 all round, which the grades below do not show. Shape / finish, next to what the same kind of session gave round 1:

| Request | `cartoon-sonnet` | `spot-sonnet` | `cartoon-opus` | `spot-opus` |
| --- | --- | --- | --- | --- |
| mouse | 4.0 / 3.5 | 3.5 / 3.5 | 4.0 / 3.5 | 4.5 / 4.0 |
| rabbit | 4.0 / 4.0 | 3.5 / 3.0 | 4.5 / 4.0 | 4.5 / 4.0 |
| fish | 3.5 / 3.0 | 3.5 / 3.0 | 3.5 / 3.0 | 4.0 / 2.5 |
| mushroom | 3.0 / 3.5 | 3.5 / 4.0 | 4.5 / 3.5 | 4.0 / 4.0 |
| open hand | | 3.0 / 3.0 | | 4.0 / 3.0 |
| mean of the first four | 3.62 / 3.50 | 3.50 / 3.38 | 4.12 / 3.50 | 4.25 / 3.62 |

- **Three of the ten pass** (4 in both): the mouse, the rabbit and the mushroom of Opus. In round 1 this grader passed both rabbits. The mud monster waits for all five to pass.
- **The mean did not move:** -0.12 in both with Sonnet, +0.12 in both with Opus, inside the noise. The two sheets are not strictly comparable: four pictures a row against two, and the old shading against the new one.
- What cost most now is the agent's: the gill still runs into the side fin (both fish), arms of a rabbit that hang free, hand creases that look stamped.

#### A fillet for each point

`blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])`: its own `k` at 2 to 8 points, even in between, so one side of a junction flows and the other folds. The design and its limits are in [k-mode-plan.md](k-mode-plan.md). Instruction 18 in the program and in the shader; Exact and Mesh show the same shape in the browser on a drop and on a mirrored pair.

`blend(head, body, k: 0.2, inward)`: the curve goes into the parts and leaves a groove between them, for the whole junction or for one point of `k[...]`. `k` is never negative in the language; inside the engine the sign carries the direction (`ops::join`), and a groove counts in `moved` like a brush, up to `k / 6`. A warning says when the curve cuts the parts apart, with the largest `k` that holds, or when they never overlapped. On two balls the warning starts at the same `k` as the loose piece in `inspect`. Views of a model with grooves take about 1.8 times as long. No evaluation round has used it yet.

- Tried on a drop, two balls and three scenes of `cartoon-opus` with one join changed, with no session (`eval-runs/k-points/sheet.png`). It is plain to see on the drop and the balls, slight on the snout of the mouse, the cheeks of the rabbit and the tail of the fish.
- Views of those three scenes take 1.1 to 1.3 times as long (the mouse is the slowest): the rays walk in shorter steps.
- Pushed on purpose: on a drop of radius 0.4, a top `k` of 1.6 is a straight ramp, at 3 the drop is gone, and past 4.3 the engine refuses (the fillet would change too fast for the rays). Nothing broke up or got holes. A far away point gets around that limit, and a plain `k` has none: `k: 1000` made a piece 2.6 tall 346 tall, in silence.
- So a `blend` now warns when `k` is over four times the radius of its thinnest part, in all its forms. None of the 95 saved scenes and examples gets the warning.
- The person approved it; the skill says when to use it. No recipe does, and **no agent has used it yet**: the next round shows whether they use it, and where they should not.

#### The third cartoon round, with `k[...]` and `inward` (`da77a6e`)

Same requests, options and models as the second round. Nothing else changed but the engine, its manual and the skill.

| Round | Model | Scripts without error | Evals per session | Lines per scene | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `inward-sonnet` | Sonnet | 10 of 10 | 2.0 | 12.8 | 1675 | 0.06 |
| `inward-opus` | Opus | 20 of 21 | 4.2 | 17.8 | 3392 | 0.21 |

All ten sessions exported. Graded blind on one sheet with the second round, by the person (`eval-runs/grades-6`) and by a fresh Fable session (`eval-runs/judge-6`). Shape / finish:

| Round | Person | Fable | Mean of the two |
| --- | --- | --- | --- |
| `spot-sonnet` | 3.70 / 3.50 | 3.40 / 3.30 | 3.55 / 3.40 |
| `inward-sonnet` | 3.60 / 3.80 | 3.60 / 3.30 | 3.60 / 3.55 |
| `spot-opus` | 4.10 / 4.00 | 4.30 / 3.30 | 4.20 / 3.65 |
| `inward-opus` | 4.60 / 4.00 | 4.20 / 3.50 | 4.40 / 3.75 |

- **The new joins were hardly used, so the round does not measure them.** `k[...]` is in one final scene (the snout of the Opus mouse) and `inward` in one (stem and cap of the Sonnet mushroom, where Fable read the groove as a notch). `at:`/`r:` is in four, as in the second round. No session got the warning of parts cut apart.
- **The difference between the rounds is inside the noise:** +0.2 in shape and +0.1 in finish with Opus, +0.05 and +0.15 with Sonnet, on the mean of the two graders. The person gave Opus +0.5 in shape and Fable -0.1.
- **The level is well above the first cartoon round** (3.44 / 3.12 with Sonnet and 3.94 / 3.19 with Opus on four requests, another sheet). The person had not graded the second round before, and sees a clear gain in shape.
- **With Opus, the rabbit and the mushroom pass with both graders** (4 or more in both marks), and the mouse with the person. The fish and the hand fail in finish with both: 3 and 3.
- The graders agree more than in the first round: correlation 0.59 in shape and 0.44 in finish, mean difference 0.62.
- **What costs now is detail, not junctions:** mouths that break up or come out uneven, eyes that stick out, gill grooves that run into a fin or sit on one side only, knobs on the tips of ears, a swollen wrist, palm lines that look stamped, spots that sink into a cap. The person: the joins are enough for now; refine the detail tools next. Also from the person: arms still sit too close to the body, and a default open pose (A or T) may help.

#### The fourth cartoon round, with the detail tools (`4800189`)

Same requests, options and models as the second and third rounds, on 2026-12-18. The engine has the close-up, the anchor on the surface, strokes that are lines, the new profile of a sweep and the fix of the ellipsoid; the skill has three recipes more, for the rabbit, the mushroom and the hand, which are three of the five requests.

| Round | Model | Scripts without error | Evals per session | Lines per scene | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `detail-sonnet` | Sonnet | 8 of 8 | 1.6 | 12.4 | 1389 | 0.06 |
| `detail-opus` | Opus | 16 of 16 | 3.2 | 16.2 | 2695 | 0.19 |

All ten sessions exported; no folder of the round has a line with `truncated`.

- **The new tools are used, this time.** Final scenes that use each, of 5: `surface` 5 with Sonnet and 5 with Opus (0 before), a brush along a `spline[...]` 3 and 4, `both_sides` 1 and 1, `k[...]` 1 and 3. A close-up (`focus`) was asked for 5 times over the Opus sessions and never by Sonnet.
- Sessions are no longer: Sonnet still exports the mushroom and the hand after one `eval`.
- Blind sheets with the third round beside it: `eval-runs/grades-7` for the person, `eval-runs/judge-7` for a fresh Fable session. Only the Fable session graded: the person found the figures too good to tell apart on this scale and left the page empty. Shape / finish, one grader:

| Round | Fable |
| --- | --- |
| `inward-sonnet` | 3.70 / 3.80 |
| `detail-sonnet` | 4.00 / 3.90 |
| `inward-opus` | 4.00 / 3.50 |
| `detail-opus` | 4.30 / 4.00 |

- Up 0.3 in shape with both models, and 0.5 in finish with Opus (0.1 with Sonnet). One grader, and the same grader gave the third round 3.6 / 3.3 and 4.2 / 3.5 on another sheet, so half of that is inside its noise. The rabbit, the mushroom and the hand also had a recipe this time.
- What it still names: mouths that break up on the mouse, lumpy ear tips on one rabbit, a gill on one side, a wrist wider than the palm, a palm line that is a straight slash (`eval-runs/judge-7/notes.md`).

#### A new list of requests

Decided with the person on 2026-12-18: the first cartoon test is near its ceiling (every Opus request at 3.5 or more, differences between rounds inside the noise) and three of its requests are now recipes. From the next round on the test is `eval/requests-cartoon-2.txt`: the mouse as an anchor to the old series, then a mud monster, an octopus, a dragon, a wizard with a hat and a staff, and a turtle, none of which has a recipe. Requests 7 and 8 are the dragon and the wizard again with every feature spelled out, to see whether the model comes out as asked and how much the length of the request weighs. The two dragons and the two wizards (4, 5, 7 and 8) are optional: the person decides before each round which of them run. With all eight, a round of Sonnet and Opus costs about 2.90 USD; with the four that always run, about 1.10. Rounds on the new list are a new series, compared with the old one only through the mouse.

First round on the new list, the baseline of the series, on 2026-12-18 with the engine at `4800189`, all eight requests, `--skill`:

| Round | Model | Scripts without error | Evals per session | Lines per scene | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `series2-sonnet` | Sonnet | 21 of 21 | 2.6 | 17.2 | 2513 | 0.08 |
| `series2-opus` | Opus | 42 of 42 | 5.2 | 24.0 | 4803 | 0.28 |

All sixteen sessions exported; no folder of the round has a line with `truncated`. The round cost about 2.90 USD, not the 2.00 foreseen: without a recipe the sessions are longer (5.2 evals with Opus against 3.2 on the old list), and the detailed dragon is the dearest request (0.46 USD with Opus, 9 evals). Graded blind by a fresh Fable session (`eval-runs/judge-8`): `series2-sonnet` 3.56 in shape and 3.81 in finish, `series2-opus` 4.44 and 4.25, over the eight requests. The person graded the same sixteen models on the grading page (`eval-runs/grades-10`): `series2-sonnet` 3.00 and 2.88, `series2-opus` 4.75 and 4.38. Both graders put Opus ahead in every request but the mud monster, which the person called a tie; the person spreads the grades wider (2 for the Sonnet dragons and wizards, 5 for most of Opus). The person gave the short dragon of Opus 3 in shape and the detailed one 5, where Fable gave both 4.5. Notes of the person: the arms of the Sonnet octopus run into each other, and the beard of its detailed wizard runs into the body and the face.

- **The models are further apart than on the old list:** 0.9 in shape, against 0.3 in the fourth round. Without a recipe Sonnet makes drafts (a dragon that reads as a winged pig, a wizard with two dots for a face) where Opus makes finished figures.
- **A request spelled out is followed.** Of the eight features of the detailed dragon, Opus has all eight and Sonnet five and two in part; of the eight of the detailed wizard, Opus all eight and Sonnet seven and one in part. The grades of the short and the long request are close with both models: the length added what was asked for, not a better figure.
- The person named the wizard, the octopus and the turtle of Opus the best models so far; they are now the examples of the repository, of the README and of the project page, with the wizard at its top. The five figures of the old list moved to `crates/barro-mesh/tests/scenes`, where the mesh tests still build them.

Proposed and not done: a sheet that shows two pictures of the same request and asks which is better, which separates good figures better than a grade from 1 to 5.

#### The new list with Sonnet 5.6 and Opus 5.6

Second round on the new list, on 2026-12-22, with the engine of version 0.1.0 (no change in the field or in the instructions since the baseline), all eight requests, `--skill`, `--model claude-sonnet-5-6` and `claude-opus-5-6`. The baseline ran Sonnet 5.5 and Opus 5.5, so only the model differs.

| Round | Model | Scripts without error | Evals per session | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- |
| `s56-sonnet` | Sonnet 5.6 | 51 of 53 | 6.6 | 6628 | 0.19 |
| `s56-opus` | Opus 5.6 | 29 of 32 | 4.0 | 7196 | 0.37 |

All sixteen sessions exported; no folder of the round has a line with `truncated`. The round cost 4.46 USD (1.52 and 2.94), against 2.81 for the baseline: Sonnet 5.6 sends two and a half times the evals of 5.5 and its scenes are about as long as those of Opus (some 44 and 41 lines without blanks and comments, counted by hand, not by the report).

A fresh session of Fable 5.2 graded the four rounds on one blind sheet (`eval-runs/judge-11`), and the person graded the two new ones on the grading page (`eval-runs/grades-11`):

| Round | Fable, shape | Fable, finish | Person, shape | Person, finish |
| --- | --- | --- | --- | --- |
| `series2-sonnet` (5.5) | 3.25 | 3.56 | | |
| `series2-opus` (5.5) | 3.88 | 3.88 | | |
| `s56-sonnet` | 4.44 | 4.06 | 4.50 | 4.12 |
| `s56-opus` | 4.50 | 4.38 | 4.62 | 4.88 |

- **The new models are better on the same engine.** On the same sheet Fable puts Sonnet 5.6 above Opus 5.5 in both grades, and no model of 5.6 below 4 in shape. Its grades for the baseline are lower than the ones it gave on 2026-12-18 (4.44 and 4.25 for Opus then): grades of two sittings do not compare, the order inside one sheet does.
- **Sonnet has caught up with Opus in shape,** 0.06 apart for Fable and 0.12 for the person, where the baseline had 0.9. What is left between them is finish: 0.3 for Fable, 0.75 for the person.
- **Where the person took points:** the Sonnet mouse (3 and 3, "the toes are only little balls under a sphere") and the finish of the Sonnet wizard (3). The person gave 5 and 5 to both turtles, both detailed wizards and the Opus octopus, dragon and detailed wizard.
- The person chose four of them for the project page and the examples: the detailed dragon of Sonnet 5.6, now on the cover and first in the README, the wizard and the mud monster of Opus 5.6 and the octopus of Sonnet 5.6. They replace the scenes of the same name from the baseline; the turtle and the mouse of Opus 5.5 stay. The person also said the scale may need adjusting, the new figures being much more detailed: not done.
- Fable did not have the whole text of the two long requests, since the sheet cuts the heading; its lists of features for them are read from the figures and are worth less than those of the baseline.

#### Where the detail goes wrong

A study of the defects the graders named in the third round, with no paid session: each one traced to the lines of its scene and fixed by hand where the tools allow (`eval-runs/detail-study/report.md` and `before-after.png`, not versioned). Its findings were not checked a second time.

- **The agent does not see the detail it makes.** `eval` answers with the four views at 384 px of the whole figure, where a mouth is about 15 by 2 pixels, and `view` cannot frame a region of the finished model. In the 20 sessions of the last two rounds `view` was called once at most, never with `size` or `part`.
- **Sessions are short:** 3 to 5 evals with Opus, 1 to 3 with Sonnet; the hand and the mushroom of Sonnet are one `eval`, `inspect`, `export`.
- **Tools:** a mouth as a carved tube needs points computed by hand to sit on the surface; a `sweep` always rounds its tip into a knob and shows bands between its cones; a stroke has two points and blunt ends, and two strokes that meet dig twice.
- **Instructions:** no recipe for a hand or a mushroom; every `crease` in the manual and the skill has `by` at the most allowed, 0.4 of `r`, and agents copy it; the bear recipe and the print table ask for arms that rest on the body.
- **The agent's choice on that run:** eyes of a fish past the surface, a gill on one side, `inward` between the stem and the cap of a mushroom, where it left a band.
- Not found out: why the two halves of the mouth of the Opus mouse differ, and small square marks inside shallow ear hollows in views of 1000 px and more.

In the order the study recommends: a close-up in `view`, an anchor on the surface that also works on joined shapes, strokes with three or more points and ends that fade, a `sweep` whose tip narrows to the end, then recipes and shallower examples. The person decided on 2026-12-18 to follow that order, and that an open pose (A or T) waits until models for games are tried: an A pose fails the print check on a 60 mm mouse, the arm would start in mid-air.

#### A close look at one part

First item of that list. `view` takes `focus: "<part>"` (`--focus` in `barro run`): the whole model is drawn, with the four views centred on that part and about twice its size; for a brush, on its strokes (`Node::region`). The answer says how many times closer it is, and that another part may be in front in some of the views. Step 4 of the server's instructions and step 7 of the skill ask for it before the review.

- On the mouse of `inward-opus`, the broken mouth that is a few pixels in the four views is plain to see in the close-up (`eval-runs/close/compare.png`).
- A close-up takes three to four times as long as the four views of the whole model at the same size (3 to 11 s at 384 px on four scenes of the round), since nearly every ray hits the model.
- It only frames named parts: a feature made inline, without a name, has to be reached through a neighbour. **No agent has used it yet.**

#### An anchor on the surface

Second item of that list. `part.surface(u, v, w)` is the place of the surface closest to `part.local(u, v, w)`: a walk down the field of the part, so it works on any shape, joined, bent or brushed ones too. A fourth number moves it out along the normal, or in when negative. It replaces the sum of squares the skill asked the agent to do for an eye, which only held on an ellipsoid.

- The bear recipe of the skill and the example of the manual use it for the nose, the eyes and the three points of the mouth; the face comes out the same, with no number worked out by hand (`eval-runs/close/cub-compare.png`).
- On the fish of `inward-sonnet`, whose eyes stuck out, changing `local` to `surface` in the one line of the eye sets them a little deeper: the difference is slight, since that eye was only just outside (`eval-runs/close/surface-compare.png`).
- A flat shape placed there still follows the axes, not the surface: a spot on a slope sits tilted. There is no rotation yet.
- To fit the client's limit, the manual lost its last line ("work from big to small"), which the server's instructions already say. **No agent has used the anchor yet.**

#### Strokes that are lines

Third item of that list. A stroke of `pinch`, `crease` or `inflate` can follow a curve, `spline[p1, p2, p3]` with 2 to 12 points, laid on the surface like the straight one; every stroke now fades out at its two ends, over a length of `r` or a fifth of the stroke; and the word `both_sides` repeats a brush on the other side of X.

- The fade is measured along the first and the last piece of the stroke, not from the closest point of it. Two other ways were tried and left marks at high zoom: a weight at each point of the stroke drew stripes across the fading end, and a distance to the end point left a pimple there.
- A stroke is cut into shorter pieces than before (0.4 of `r`, up to 40 straight or 64 curved): a bend between two long pieces showed as a tick beside the groove.
- The mouth of the bear recipe is now a `crease` along a spline instead of a thin `sweep` carved out: one line less, no rim around the mouth, and softer (`eval-runs/close/strokes-compare.png`). It needed a narrow brush and `by` at about a third of `r` to read as a smile, so that is what the manual and the skill say; the study had suggested 0.15 to 0.2, which was too faint here.
- `both` was the word at first, but scenes already name a part `both`; `both_sides` cannot name a part.
- Scenes written before change a little: the ends of their strokes are no longer blunt. Not done from the list: two strokes that cross still add up instead of keeping the deeper one.
- Exact and Mesh draw the same in the viewer. **No agent has used any of this yet.**

#### The profile of a sweep

Fourth item of that list, without the flat section. Only `spline.rs` changed: the evaluators still get a chain of cones.

- **No knob:** the curve through `radius[...]` keeps the slope of its last stretch up to each end, where it used to level off. An ear `radius[0.065, 0.09, 0.05]` now narrows to its tip.
- **No lines across:** that curve was cut off where it passed the radii it was given, which left two creases around the thinnest place of a stem. It is now a curve that never passes them (flat where they turn from growing to shrinking).
- **Fewer bands:** a sweep gets more cones when its outline turns (the centre line and the profile together), about 3 degrees a cone, 128 at most, and spends half of them where it turns. Views of a model with such sweeps take about 40% longer to draw; 1.5 degrees was tried, cost 100% and looked the same in clay.
- What is left: a faint band where the profile is thinnest, seen only in the curvature view, and the section is still round, so a blade or a wrist needs an ellipsoid. Scenes written before change a little: tips are thinner and a start that widens does so sooner.
- Pictures before and after: `eval-runs/sweep/compare.png`.

#### Square steps in the views of a carved shape

Found by the person on 2026-12-18, on a boot whose mouth is carved with a capsule joined to a flat ellipsoid: in the top view the agent gets, the edge of the hole came out in steps of 8 pixels, while the viewer drew it round.

- **Cause:** the distance of an ellipsoid is an estimate, and deep inside a flat one it grew with the long radii, to 2.5 times the distance on that boot. `step_scale` allows for 1.43. The views are traced in blocks of 8 by 8 pixels that share one wide ray; a ray that crossed the inside of the shape carved out stepped past the edge, and the whole block started behind it.
- **Fix:** inside, the estimate is held to the way out straight along each axis, which the distance never passes (`ellipsoid` in `ops.rs`, case 2 of `map` in `sdf.wgsl`). The worst ratio inside is now 1.18. The surface does not move; values deep inside a flat ellipsoid are smaller.
- The test that guarded the estimate only looked outside the surface; one for the inside was added.
- Before and after: `eval-runs/blocky/compare.png`.

#### Recipes for the detail

Fifth item of that list, in the skill only: no engine change.

- Three recipes more, each a scene that a test builds: the head of a rabbit with ears as flat ellipsoids hollowed and then leaned with `bend`; a mushroom with the cap carved from below, a plain `blend` at the stem and spots set into the cap with the fourth number of `surface`; an open hand with a flat palm and wrist, the thumb joined with `k[...]` and one wide shallow crease (`eval-runs/recipes/draft.png`).
- The creases of the finger in the realistic part and the first `crease` of the manual are shallower (a fifth and 0.3 of `r`, they were at 0.4, the most allowed).
- **These are three of the five requests of the cartoon rounds.** A next round measures the recipes as much as the engine on the rabbit, the mushroom and the hand: compare it with the earlier ones knowing that, or add requests the skill has no recipe for.

#### A second grader

A fresh session of Fable 5.2 graded the same three sheets with the same scale, without the keys or the first grades (`eval-runs/judge`). Forty different models; repeated ones are averaged.

| Round | Shape, person | Shape, model |
| --- | --- | --- |
| `detail` (Sonnet, phase 2) | 2.30 | 2.90 |
| `phase3-widen` (Sonnet) | 2.35 | 2.90 |
| `review-sonnet` | 2.20 | 2.90 |
| `manual-sonnet` | 2.40 | 2.80 |
| `phase2-opus` | 3.90 | 4.10 |
| `phase3-opus` | 3.30 | 3.60 |
| `review-opus` | 3.50 | 4.00 |
| `manual-opus` | 3.40 | 4.20 |

- **Shape: the two agree.** Correlation 0.79; of the pairs of one request that both rank, they order 88 of 105 the same way. The model grades 0.5 higher on average. Agreement is weak on the cat (0.2) and fair on the fish (0.5).
- **Smoothness: they do not** (0.23). The scale never said what it meant: the person was unsure whether a rigid shape should lose points, and whether to expect a cartoon or a realistic animal. Do not use these smoothness grades. `eval/rubric.md` now defines both grades (`finish` takes the place of smoothness, and the target is a cartoon); grades from here on are a new series.
- **Both put Opus 1.1 to 1.2 above Sonnet, and both see no change in Sonnet** over four setups.
- **Both put `phase3-opus` about 0.5 below `phase2-opus`.** The model sees that loss undone in the later rounds; the person does not.
- It recognised the repeated pictures, so its repeats say nothing about how steady it is, and it is of the same family as the models it grades. It can screen rounds for shape; the person's grade decides.
- Flaws it named most: parts that look stuck on (thighs, side fins, base of the thumb), pinches where fins and tails join, bare primitives (disc tails, cone eyes, oval caps, cylinder wrists), ears of the wrong animal.

To compare engines with the same model, the older engine was built in a separate worktree (`git worktree add --detach <dir> <commit>`, build there, run that copy's `eval/run.py` with `--out` pointing back to `eval-runs/`).

#### The round with `guide` and the examples

A first round on 2026-12-28 (`guide-sonnet56`, deleted) had `guide` read in three of four sessions and none of `layer`, `stretch`, `grab` or `within` used: the turtle read `brushes` and still drew its plates with eleven creases. The four were named in one sentence of the skill, with no scene that used them. The reference and the skill then got two scenes each: a shell with plates (`layer`, `within`) and a neck, a muzzle and a belly fixed in place (`stretch`, `grab`).

The round after that, `examples-sonnet56`: the engine of the working tree, requests 1, 2, 3 and 6 of `eval/requests-cartoon-2.txt`, `--skill` and `--model claude-sonnet-5-6` (the alias `sonnet` is Sonnet 5.5 on this machine). The pair is the same four sessions of `s56-sonnet`.

| Round | Scripts without error | Evals per session | Guides read | Sculpting operations left | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- |
| `s56-sonnet`, the four | 26 of 27 | 6.8 | no such tool | 7, 2, 1, 8 | 5725 | 0.17 |
| `examples-sonnet56` | 24 of 25 | 6.2 | 0, 2, 2, 0 | 6, 1, 2, 6 | 7020 | 0.24 |

All four exported; no folder has a line with `truncated`. The round cost 0.96 USD.

- **The turtle used `layer` and `within`:** seven plates, five lines, each `within: shell`, from the scene of the skill and with no `guide` read. Its pair drew grooves.
- **The octopus used `grab`** on the head in its first scripts, after reading `deformations`, and left it out of the scene it exported.
- **`stretch` was not used,** and the mouse and the monster used none of the four.
- **Graded by the owner on the page, blind, against `s56-sonnet`:** shape 5.00 and finish 5.00 for `examples-sonnet56`, 4.50 and 4.75 for `s56-sonnet`. The whole difference is the mouse of `s56-sonnet` (3 and 4: its hands melted); the other three requests got 5 and 5 on both sides, and the note on the turtle with plates was that the new tool was put to good use. With every other grade at the top, these four requests no longer tell the two rounds apart.

#### The new operations asked for by a picture

On 2026-12-28, four sheets from an image model, each drawn to call for one operation: an armadillo with raised plates and bands (`layer`), a baby giraffe (`stretch`), a sitting bulldog with jowls and a sagging belly (`grab`), a sheep with wool on the body only (`within`). They were requests 7 to 10 of `eval/requests-reference.txt`; the giraffe, its sheet and its session were deleted with `stretch` on 2026-12-29, so the bulldog and the sheep are now 8 and 9. Round `tools-ref-sonnet56`: `--only 7-10`, `--skill`, `--model claude-sonnet-5-6`, the engine of `sculpting-tools`.

| Session | Evals | Without error | Guides read | New operations | Overlap front, right, back | USD |
| --- | --- | --- | --- | --- | --- | --- |
| armadillo | 9 | 7 | `brushes` | six `layer` in the first scene, one left in the last | 0.95, 0.93, 0.95 | 0.53 |
| baby giraffe | 3 | 3 | none | none | 0.93, 0.92, 0.93 | 0.17 |
| bulldog | 8 | 7 | `brushes` | none | 0.92, 0.93, 0.92 | 0.41 |
| sheep | 5 | 5 | `brushes`, `relief` | none | 0.95, 0.94, 0.95 | 0.36 |

All four exported, made one set and named the views as listed; 22 of 25 scripts without error; 1.47 USD in all; no line with `truncated`. Not graded.

- **Only `layer` was reached for,** by the armadillo, which then replaced five of its six plates with shapes and grooves and kept one, on the head.
- **The other three did the work with shapes:** the giraffe drew the long neck as a `sweep` of the right length at once, so there was nothing to stretch; the bulldog built jowls, muzzle and belly as parts of their own; the sheep covered the body with balls instead of a relief kept `within` it.
- A picture gives the proportions before the first script, so `stretch` and `grab`, which fix a proportion found wrong, have nothing to fix. They would show in a correction asked for after a model exists, not in a first build.

### The shapes after 0.2.0, asked for by five requests

On 2026-12-29, a list of its own, `eval/requests-shapes.txt`: a girl with long wavy hair, a pig with a curly tail, a lion with a mane, an octopus, a gift box with a ribbon and a bow. Each has something one of the new shapes is for and none names an operation. Round `shapes-opus56`: `--skill`, `--model claude-opus-5-6`, the engine of `dev` at `739bb86`, the five sessions at the same time, so the minutes are high. Do not compare it with the cartoon rounds.

| Session | Evals | Without error | Guides read | New shapes in the last scene | Minutes | USD |
| --- | --- | --- | --- | --- | --- | --- |
| girl with long wavy hair | 6 | 6 | `brushes`, `coils`, `locks`, `copies` | a `lock` with `turns`, `amplitude`, `flat` and `copies` with `vary` down the back; four waving `sweep` on each side laid `on:` the cap of hair; a band as the mass behind | 17.0 | 0.77 |
| pig with a curly tail | 3 | 3 | `brushes`, `coils`, `locks`, `deformations` | the tail is a coil (`turns: 1.5`, `amplitude[0, 0.105, 0.085]`); the ears are bands | 10.6 | 0.29 |
| lion with a mane | 3 | 3 | `brushes`, `locks`, `copies` | three rings of `sweep` with `copies` about `axis: front` and `vary` | 13.6 | 0.35 |
| octopus | 3 | 3 | `brushes`, `copies` | none: four arms written out and mirrored | 7.6 | 0.34 |
| gift box with a ribbon and a bow | 3 | 3 | `brushes`, `locks` | 23 bands: the ribbon and the loops of the bow, and the box itself, built of flat bands since the language has no box | 16.1 | 0.40 |

All five exported; 18 of 18 scripts without error; 3.6 evals a session; 2.15 USD in all; no line with `truncated`. Graded by the owner on the grading page the same day, the round alone (`eval/grade.py page` now takes one round too): shape 4.80, finish 5.00. The girl with long wavy hair has shape 4 and the other four 5; every finish is 5. No notes were written.

- **Four of five used the new shapes, with no error and without being told to:** the coil, the band, `lock`, `on:` and `copies` with `vary` all appear in a final scene. That is the opposite of the round of `layer`, `grab` and `within`, where the operations were read and left: these are shapes, which a first build calls for, not corrections.
- **The octopus read the guide of `copies` and wrote its arms by hand:** eight arms that each curl their own way are not copies about an axis with chance variation. Not a defect of the guide.
- **The gift box shows a gap that is not about hair:** there is no box, and the agent made one out of five bands and three more to fill it.
- **The hair over the forehead of the girl was the weak point, by the owner's eye** ("the join of the hair is not good, very artificial"): four thick tubes a side, each from the middle of the head and each mirrored, so each met its mirror head-on and they stood as a stack of arches. The engine did what the script said. The skill now has a recipe, hair with a fringe: a cap of hair under the locks, every lock from the crown, the back and the sides one line with its copies and the fringe a second, shorter line with its own copies in the gap over the face; the guide of "copies" says the same in a sentence. The girl alone was run again with it (`shapes-opus56-fringe`, 5 evals, all without error, 4 guides, 0.58 USD): the session wrote the back and the fringe as the recipe has them, both from the top of the scalp and laid on the cap, and one `lock` mirrored down each side of the face; no arches. Not graded yet.
- The girl of the second run, the pig and the lion are in `examples/` and on the project page, the girl at its top with 40,000 triangles, since 9,000 melt her strands together; the page is built from `da1a774`, a commit of `main`: the first try was built from a commit of `dev` and failed, since GitHub deletes that branch when its pull request is merged.
- A first try of the round started nothing: the login of the command line had run out, and every session ended with `unrecognized_model` before it reached the model. Nothing was spent.

### Building on a model made elsewhere, asked for by three requests

On 2027-01-01, with the engine of 0.4.0 and Opus 5.6 with the skill, into `eval-runs/mesh-opus56`: a first look, not a series yet. `eval/run.py` takes a line `request | file.stl` (or `.obj`, `.glb`), copies the file into the folder of the session and tells the agent to read it with `mesh` and build on it, with `--height` as the height of that model. The three: a bald cartoon man from words alone; a head of hair for that man, exported from the first session as an STL of 60 mm; a new head of hair for a bald girl made in another program (a GLB of 100,000 triangles, of the owner's other project and not in this repository, at 170 mm).

| Request | Scripts without error | Evals | Looks | Guides read | Inspects | Exported | Minutes | Tokens written | USD |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| the bald man | 4 of 4 | 4 | 9 | 2 | 3 | yes | 3.0 | 6098 | 0.60 |
| hair for the man | 6 of 6 | 6 | 7 | 3 | 3 | yes | 6.2 | 7918 | 0.52 |
| hair for the girl | 10 of 10 | 10 | 11 | 3 | 7 | yes | 13.5 | 11468 | 0.97 |

The round cost 2.09 USD. No grades yet: the owner has the three pictures.

- **Both hair sessions read the mesh, built on it and exported twice**, the hair alone and the hair with the figure (`with_mesh`), and cut the hair by the figure with `carve(..., offset(mesh, by: -d), k: 0)`, so it sinks a little into the head and the two fuse in a print. Both read the groups `meshes`, `locks` and `copies` before the first script. No script failed.
- **The session of the girl read her head again with `only`**, on its own (a sphere around the head, `detail: 160`), and cut the hair by that finer piece.
- **Neither laid its locks on the mesh, and that was the better choice.** Both put an ellipsoid fitted to the head where the head is, wrote `on:` with it, and cut the result by the mesh. Tried afterwards on the scene of the girl, with `on:` changed to the mesh (the whole one, and the piece read with `only`): the locks climb over the ears as lumps and the fringe goes into the eye sockets, since a line laid on a real head follows everything on it. A smooth shape fitted to the skull is the thing to lay hair on; the mesh is what it is cut by. `on:` with the mesh itself is for what hugs the surface where it is smooth: a strap, a seam, a band on a limb. Neither the guide nor the skill says this; the sessions found it alone.
- The second session gave the mesh `height: 2` of its own choice and `mm: 60`, which is right; the third kept the 1.7 of the figure.

### The patterns of the relief and `smooth`, asked for by three requests

On 2027-01-01, with the engine of `dev` at `65c325f` (`--bin target/review/release`) and Opus 5.6 with the skill, into `eval-runs/sculpt-opus56`: the turtle of the second cartoon list, and its spelled-out dragon twice, from the words alone and with the sheet `dragon-sitting.png`. None names an operation.

| Request | Scripts without error | Evals | Looks | Guides read | Inspects | Exported | Minutes | Tokens written | USD |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| the turtle | 3 of 3 | 3 | 6 | 1 | 2 | yes | 1.5 | 4513 | 0.48 |
| the dragon, words | 5 of 5 | 5 | 8 | 3 | 4 | yes | 4.2 | 12471 | 0.66 |
| the dragon, words and sheet | 6 of 6 | 6 | 14 | 4 | 5 | yes | 7.3 | 19945 | 1.10 |

The round cost 2.24 USD. No reply was cut. No grades yet: the owner has the three pictures.

- **No session wrote `noise`, with a pattern or without, and none wrote `smooth`.** None read the group `relief`; all three read `brushes`, where `smooth` now is. The round says nothing about either tool.
- The turtle has its shell as the skill teaches it: six `layer`, one for each plate, and five `crease`. The plates are round with wide gaps, not a pattern that covers the shell. That recipe is what kept the session from the relief.
- The dragon from words has belly bands from nine `crease`, spikes and a tail around the feet; the one from the sheet has a smooth skin and overlaps of 0.95, 0.91 and 0.94 with the front, right and back of the sheet, the views named as listed.

**Again the same day, after the skill was changed**, into `eval-runs/sculpt-opus56-b`: its step on sculpting now names the pattern for each kind of skin and sends to the group `relief`, a recipe covers a body with scales in one line, and the review names `smooth` for a hard line where two parts meet. Same engine, model and requests.

| Request | Scripts without error | Evals | Looks | Guides read | Inspects | Exported | Minutes | Tokens written | USD |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| the turtle | 4 of 4 | 4 | 7 | 1 | 3 | yes | 1.4 | 4575 | 0.48 |
| the dragon, words | 3 of 3 | 3 | 6 | 5 | 2 | yes | 4.2 | 11262 | 0.56 |
| the dragon, words and sheet | 6 of 6 | 6 | 16 | 4 | 5 | yes | 8.9 | 19891 | 1.15 |

It cost 2.19 USD. No reply was cut. No grades yet.

- **The dragon from words used two patterns**, after reading `relief`: `scales` along `down` within the torso (`scale: 0.13, amp: 0.012`) and `stripes` along `up` within a belly plate, in place of the nine `crease` of the first run. Both built at the first try. The scales show on the back and the flanks, under the wings; the stripes read as belly bands.
- **The dragon from the sheet read `relief` and wrote no relief**: the sheet has a smooth skin, and it kept to it. Overlaps 0.93, 0.92, 0.92.
- **The turtle did not change**: only `brushes` read, the shell by `layer` again, as the recipe above the new one teaches.
- **No session wrote `smooth`**, in either run. Nothing in these three had a hard junction to fix, so this says little; it is still unmeasured.

## Checks at the last update

`cargo test --workspace`, `cargo clippy --workspace --all-targets` and `cargo fmt --all --check` pass. The viewer was last checked whole in a browser with WebGPU at `d70b632`: exact and mesh surfaces, the four view modes, orbit, wireframe and live update on save; the grading page on 2026-12-18. On the changes that made strokes into lines and that changed the profile of a sweep, only exact against mesh was compared. The row of the checks that names the parts needing supports was seen in a browser on 2026-12-23. The check of slender parts on the bed needs a height and does not show in the viewer. The checks of a scene for printing were seen in a browser on 2026-12-24 after the target line went in; a scene with `target display` was not opened in the viewer.
