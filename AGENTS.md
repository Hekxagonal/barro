# Barro: notes for agents

Barro is a headless Rust engine that models organic shapes from structure and intent, driven by an agent. The plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md); read the phase you are working on before changing anything. Where the work stands, what is open and what the evaluation rounds showed is in [docs/status.md](docs/status.md): read it first, and update it when a phase moves, an open item closes or a round is run.

## Language

Everything the product shows or returns is written in English:

- the viewer page (`crates/barro-viewer/assets`): labels, hints, log, number and time formats;
- what the engine answers: diagnostics (message and help), warnings, and later the MCP tool results and server `instructions`;
- CLI output and `--help`;
- the README and the example scenes in `examples/` (file names, part names and comments);
- code, comments, identifiers and test names.

Do not add text in another language to any of these, and do not add a second language or a translation layer.

The only exception is the planning document, which is in Portuguese. Leave it as it is unless asked.

## Checks

Run all three before saying a change is done:

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

A change to the viewer page is also checked in a browser: `cargo run -p barro-cli -- run examples/two-spheres.barro --viewer --watch`. The grading page (`/grade`) only has models when an MCP client calls `grade` on a server started with `--viewer`: drive the binary over stdio, as `crates/barro-mcp/tests/stdio.rs` does.

A change to the language is also made in `crates/barro-lang/spec.md`: that file is what the agent reads, and a test builds its examples. `barro spec` prints all of it. The MCP server puts the core (shapes, basic operations, anchors, scene, example) into the description of `eval` and gives each group of further operations through the `guide` tool: a group is a section whose heading is in `TOPICS` in `crates/barro-mcp/src/main.rs`, and its first paragraph, which names every operation of the group and what it is for, is the line the server's instructions list. A new operation goes into a group, not into the core; a new group is a new section and a new entry of `TOPICS`.

A parameter that is new, or whose meaning, default or limit changes, is also written into `docs/language.md`, the reference for people; a test builds its scenes too.

Claude Code cuts the instructions of a server and the description of a tool at 4096 characters and tells nobody but its log. A test in `crates/barro-mcp/src/main.rs` fails when a text passes the limit: shorten the text or move it into a group of `guide`, whose answer is not cut; do not raise the number. After an evaluation round, check that the client's log has no line with `truncated`.

A change to the tools, to the language or to what the checks say is also reflected in `skills/barro/SKILL.md` when it changes how an agent should work.

A change to how the field is computed is made in two places that must agree: `Program::run` in `crates/barro-sdf/src/program.rs` and `map` in `crates/barro-viewer/assets/sdf.wgsl`, which runs the same bytecode on the GPU. A new instruction also goes into `Program::bytecode` and its test. A test validates the shader, but only a browser shows that both draw the same model: compare Exact and Mesh in the viewer.

A new operation that moves the surface or stretches space keeps the ray steps safe: warps go into `stretch`, brushes and relief into `moved`, both in `program.rs`, and the test `a_safe_step_never_crosses_a_deformed_surface` covers it.

A change to the MCP server is also exercised over stdio; `crates/barro-mcp/tests/stdio.rs` talks to the real binary. The server never writes to standard output outside the protocol: messages for people go to standard error.

## Releases

A release is a tag `v<version>`; `.github/workflows/release.yml` does the rest, and the README says how under "Releasing". Never push a tag, publish to npm or create a GitHub release without the owner asking for that version: none of them can be taken back. Before a tag, `version` in `Cargo.toml` and in `npm/package.json` and a section of `CHANGELOG.md` say the same version, and a run of the workflow started by hand has built the four targets.

The launcher in `npm/` writes only to standard error: its standard output is the MCP protocol of the server it starts.

## Agent evaluation

`eval/run.py` starts paid model sessions: run it only when asked, and say what a round will cost before starting one (about 0.15 to 0.20 USD a session with Sonnet, 0.50 with Opus).

- Build the release binaries first; the script uses `target/release`.
- Keep rounds comparable: the same requests (`--requests eval/requests-cartoon-2.txt` now, where 1, 2, 3 and 6 always run and the two dragons and the two wizards, 4, 5, 7 and 8, are optional: ask the user before each round which of those to run; `eval/requests-cartoon.txt` up to the fourth cartoon round, `--only 1-4` in the first one and `--only 1-5` from the second on; `--only 1-5` of `eval/requests.txt` up to the `manual` rounds), the same model and `--skill`, one new folder per round under `eval-runs/`. That folder is not versioned, so write the numbers of a round into `docs/status.md`.
- Modelling from a picture is a series of its own: `--requests eval/requests-reference.txt`, where each line carries its sheet and the true views, `--only 1-4` always and the wizard (5) only when the user says so. Do not compare its grades with the cartoon rounds. `barro eval-report` adds, for these sessions, whether a set was made, whether the views were named as listed, how often `match` was asked and the overlap of the model that was left.
- To compare with an older engine, build that commit in a separate worktree and run the current `eval/run.py` with `--bin <worktree>/target/release`, so that both rounds use the same prompt and the same isolation. An older engine does not know newer operations: give it a skill that fits with `--skill <file>`. To measure the engine alone, port changes of instructions (the server's `INTRO`, what `inspect` and `export` answer, the skill) to the worktree first. Remove the worktree afterwards.
- The sessions are isolated (`ISOLATION` in `eval/run.py`): no settings, `CLAUDE.md`, `AGENTS.md`, plugins, memory or built-in tools. Keep it that way; rounds up to `phase3-opus` were not isolated, so do not compare new rounds with them.
- The report counts; it does not grade. Shape is graded by a person, on the grading page: `python eval/grade.py page --out eval-runs/<name> --requests <file> <round> <round>` starts `barro-mcp --viewer`, shows every request on one page, a row for each with its models in 3D under letters, in an order that changes with the request, and writes `grades.md` when the person sends with every grade given; give the person the address it prints, and read the grades with `score` when it ends. Keep listening the whole time the person grades: start the command as a background task of your own tools, the kind that tells you when it ends, never detached with `&` or in another terminal, and answer the person as soon as it ends. The server of the page closes when the grades are written, so a person left without an answer sends again and gets an error. The same goes for the `grade` tool called directly: after putting models up, call it again without `models` and keep calling until the answer comes. `sheet` still draws the same rounds as pictures, for a model session that grades; when a person fills that page and does not read English, translate it and keep the headings `## <request>`, the letters and the order of the columns. `eval/rubric.md` says what the grades mean: give it, whole, to whoever grades, a person or a model session, and do not compare grades given with another rubric. Do not fill it in yourself, and do not tell the person which letter is which round before they finish.
- After every round, write it into the table of `docs/status.md`, which lists all of them.
- Always ask the user before updating the comparison (the two sheets and "Rounds compared" in the README): say which round would go in and which one it would replace, and wait for a yes. Then:
  1. if the round has a comparable pair (same requests and `--skill`, with only the model or only the engine different), add it to `ROUNDS` and to the pairs at the end of `eval/compare.py`, replacing the round it supersedes, and run `python eval/compare.py`. It costs nothing: it only reads rounds already run;
  2. look at both sheets (`docs/img/eval-models.png` and `docs/img/eval-engines.png`), then update the table and the conclusions under "Rounds compared" in the README. Take the numbers from `barro eval-report`, and rewrite a conclusion that no longer holds instead of adding one beside it.
- A comparison sheet never has more than 5 rows (one row is one request). When a round covers more requests, ask the user which 5 to show; the numbers of the whole round still go into `docs/status.md`.
- The rounds live only on the machine that ran them. If a folder that `eval/compare.py` names is missing, keep the sheets as they are and say so; do not run a paid round to get it back.

## Rules from the plan

- `barro-core` knows nothing about MCP, the CLI or the viewer. The viewer only listens to the core's events and never changes the scene. The one thing a page sends back is the grades of the grading page (`grading.rs`), which go to whoever put the models up, not to the core.
- The renderer and the mesher read the SDF graph; they do not know the language.
- An error message says what to fix and where (line and part), with an example or a suggestion.
- The MCP server only writes inside its output folder, whatever file name it is asked for.
- Nothing enters this repository only because the sister project (rig, UV, textures, animation) might need it.
