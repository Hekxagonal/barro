# Status

Where the work stands against the plan in [planejamento.md](planejamento.md), what is still open and what the agent evaluation has shown so far. Last updated on 2026-12-15; update it when a phase moves.

## Phases

| Phase | State |
| --- | --- |
| 0 · Foundation and viewer | done |
| 1 · MVP | done |
| 2 · Feedback and quality | built; one exit criterion not checked (see below) |
| 3 · Sculpting | built; the speed criterion is met, the shape criterion is not shown |
| 4 · Distribution | not started |

## Open items

### Exit criteria

- **Phase 2, a real print.** The plan asks for a figure modelled by the agent and printed without repair. Nobody has recorded doing it.
- **Phase 3, shape score.** The plan asks for the human shape grade to rise 0.5 point over the 20 requests. The rounds below do not show it: with the same model on both engines the pictures are of the same level. Either accept phase 3 on what it does deliver, or work on making the agent refine more before grading again. This is a decision for the owner of the project.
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

### Phase 4, all of it

- WASM build published to npm, to run with `npx`.
- Documentation and a gallery of examples.
- Release 1.0.

### Smaller things noticed on the way

- The viewer's shader takes a few seconds to compile on the first load of the page; the mesh shows until then.
- In the exact view the floor grid is always drawn behind the model, also when the camera looks from below.
- No rotation of parts; an operation for it is not in any phase.
- Sonnet stops after about two evals even with the skill asking for rounds of detail, and then lists defects it could have fixed. The instructions, the skill and the first clean `inspect` now ask for a review of the shape before export, `export` warns when nobody looked at the revision in the file, and the skill has recipes for fingers, hind legs and faces. The first rounds with it (`review-sonnet`, `review-opus`) iterate and sculpt more; nobody has graded the shapes yet.

## Agent evaluation so far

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
- **Sculpting did not raise the shape, it shortened the work.** With Opus the pictures of phase 2 and phase 3 are of the same level; on phase 3 the hand took 19 parts instead of 34 and the dog 3 evals instead of 11, with no failed script.
- **Sonnet barely sculpts.** Over three rounds on phase 3 it used a brush in four of fifteen models, and `bend` in three. Opus used brushes in four of five (`crease` and `inflate`; never `pinch`, `bend` or `noise`).
- **Errors found while writing the recipes of the skill, and fixed:** a stroke that started in an earlier groove was refused as not reaching the surface, and `mirror_x` warned about a groove on a part that its copy does not touch.
- **Errors that the rounds found and that are fixed:** a negative `by` now answers with the value to write; a brush deeper than 0.4 of its radius is widened with a warning instead of refused. No round has exercised the widening yet.
- **Five requests, one session each, is a small sample.** Differences of one model between rounds (a fish that came out flat, a cat without a tail) are within what two runs of the same setup differ by.

The four comparable rounds (`detail`, `phase3-widen`, `phase2-opus`, `phase3-opus`) are drawn side by side in the [README](../README.md#rounds-compared); `python eval/compare.py` makes the sheets.

### Isolated rounds

A new series, not comparable with the table above: isolated sessions, the prompt without "what is left to improve", and the review of the shape in the instructions, the skill and the tools. Same five requests, 60 mm, `--skill`, engine `acff645`.

| Round | Model | Scripts without error | Evals per session | Lines of the final script | Models with a brush | Tokens written | USD per session |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `review-sonnet` | Sonnet | 16 of 17 | 3.4 | 18.2 | 4 of 5 | 2666 | 0.09 |
| `review-opus` | Opus | 29 of 29 | 5.8 | 30.8 | 4 of 5 | 5542 | 0.30 |

For reference, on the old setup Sonnet (`phase3-widen`) sent 2.2 evals and wrote 14.8 lines with a brush in 2 of 5 models, and Opus (`phase3-opus`) sent 4.4 and wrote 19.8 with a brush in 4 of 5. Isolation, prompt and instructions changed together, so the rounds do not say which one did it.

- **The recipes are used.** Hind legs with a hock, mouths, toes, knuckles and nails showed up in both rounds.
- **The review asked by `inspect` changes little.** It appeared in eight of ten sessions and only one (the mushroom of Sonnet) evaluated anything after it. Most of the gain seems to come from the instructions and the skill.
- **The warning of `export` works, late.** The one session that got it looked at the model after exporting. Opus looked at the last revision before exporting in every session.

To compare engines with the same model, the older engine was built in a separate worktree (`git worktree add --detach <dir> <commit>`, build there, run that copy's `eval/run.py` with `--out` pointing back to `eval-runs/`).

## Checks at the last update

`cargo test --workspace` (119 tests), `cargo clippy --workspace --all-targets` and `cargo fmt --all --check` pass. The viewer was last checked in a browser with WebGPU at `d70b632`: exact and mesh surfaces, the four view modes, orbit, wireframe and live update on save.
