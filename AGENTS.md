# Barro: notes for agents

**Read [docs/README.md](docs/README.md) first.** It is the index of the documentation: find your task there and open the documents it names, before you change anything. Do not read all of `docs/`; the plans and the evaluation log are long and mostly history.

Barro is a headless Rust engine that models organic shapes from structure and intent, driven by an agent. It is public, 0.1.0 was its first release, and it takes contributions from outside.

## Before and after a change

1. Read the index, then [docs/status.md](docs/status.md): where the work stands and what is open.
2. Work on a branch from `main` and propose the change as a pull request. Never push to `main`.
3. Keep to what was asked. Something else that looks wrong goes into the pull request's text, not into its diff.
4. In the same change, update the documents it makes untrue:
   - `docs/status.md`, when a phase moves or an open item closes or appears;
   - `CHANGELOG.md`, under "Unreleased", when someone who uses Barro would notice;
   - `docs/README.md`, when a document is added, moved or removed.
5. Run the checks below and say which ones ran and what they answered.

Ask the owner of the project first, whoever you work for, before anything that costs money or cannot be taken back: an evaluation round, a tag, a release, a publication, deleting folders of `eval-runs/`.

## Language

Everything the product shows or returns is written in English:

- the viewer page (`crates/barro-viewer/assets`): labels, hints, log, number and time formats;
- what the engine answers: diagnostics (message and help), warnings, the MCP tool results and the server's `instructions`;
- CLI output and `--help`;
- the documentation and the example scenes in `examples/` (file names, part names and comments);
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

## Changes that touch more than one place

A change to the viewer page is also checked in a browser: `cargo run -p barro-cli -- run examples/two-spheres.barro --viewer --watch`. The grading page (`/grade`) only has models when an MCP client calls `grade` on a server started with `--viewer`: drive the binary over stdio, as `crates/barro-mcp/tests/stdio.rs` does.

A change to the language is also made in `crates/barro-lang/spec.md`: that file is what the agent reads (the section on sculpting goes into the MCP server's instructions, the rest into the description of `eval`, and all of it into `barro spec`), and a test builds its examples.

A parameter that is new, or whose meaning, default or limit changes, is also written into `docs/language.md`, the reference for people; a test builds its scenes too.

Claude Code cuts the instructions of a server and the description of a tool at 4096 characters and tells nobody but its log. A test in `crates/barro-mcp/src/main.rs` fails when a text passes the limit: shorten or move text, do not raise the number. After an evaluation round, check that the client's log has no line with `truncated`.

A change to the tools, to the language or to what the checks say is also reflected in `skills/barro/SKILL.md` when it changes how an agent should work.

A change to how the field is computed is made in two places that must agree: `Program::run` in `crates/barro-sdf/src/program.rs` and `map` in `crates/barro-viewer/assets/sdf.wgsl`, which runs the same bytecode on the GPU. A new instruction also goes into `Program::bytecode` and its test. A test validates the shader, but only a browser shows that both draw the same model: compare Exact and Mesh in the viewer.

A new operation that moves the surface or stretches space keeps the ray steps safe: warps go into `stretch`, brushes and relief into `moved`, both in `program.rs`, and the test `a_safe_step_never_crosses_a_deformed_surface` covers it.

A change to the MCP server is also exercised over stdio; `crates/barro-mcp/tests/stdio.rs` talks to the real binary. The server never writes to standard output outside the protocol: messages for people go to standard error.

## Releases

A release is a tag `v<version>`; `.github/workflows/release.yml` does the rest, and the README says how under "Releasing". Never push a tag, publish to npm or create a GitHub release without the owner asking for that version: none of them can be taken back. Before a tag, `version` in `Cargo.toml` and in `npm/package.json` and a section of `CHANGELOG.md` say the same version, and a run of the workflow started by hand has built the four targets.

The launcher in `npm/` writes only to standard error: its standard output is the MCP protocol of the server it starts.

## Agent evaluation

`eval/run.py` starts paid model sessions: run it only when the owner asks, and say what a round will cost before starting one. Read [eval/README.md](eval/README.md) before you run, grade or compare a round. Every round is written into [docs/evaluation-log.md](docs/evaluation-log.md).

## Project page

`source` in `page/content.json` names the commit the page is built from. It has to be a commit of `main`: pull requests are squashed, so a commit of a branch disappears after the merge and the page stops publishing.

## Rules from the plan

- `barro-core` knows nothing about MCP, the CLI or the viewer. The viewer only listens to the core's events and never changes the scene. The one thing a page sends back is the grades of the grading page (`grading.rs`), which go to whoever put the models up, not to the core.
- The renderer and the mesher read the SDF graph; they do not know the language.
- An error message says what to fix and where (line and part), with an example or a suggestion.
- The MCP server only writes inside its output folder, whatever file name it is asked for.
- Nothing enters this repository only because the sister project (rig, UV, textures, animation) might need it.
