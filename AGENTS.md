# Barro: notes for agents

Barro is a headless Rust engine that models organic shapes from structure and intent, driven by an agent. The plan, in Portuguese, is in [docs/planejamento.md](docs/planejamento.md); read the phase you are working on before changing anything.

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

A change to the viewer page is also checked in a browser: `cargo run -p barro-cli -- run examples/two-spheres.barro --viewer --watch`.

A change to the language is also made in `crates/barro-lang/spec.md`: that file is what the agent reads (it goes into the MCP server's instructions and `barro spec`), and a test builds its examples.

A change to the tools, to the language or to what the checks say is also reflected in `skills/barro/SKILL.md` when it changes how an agent should work.

A change to the MCP server is also exercised over stdio; `crates/barro-mcp/tests/stdio.rs` talks to the real binary. The server never writes to standard output outside the protocol: messages for people go to standard error.

## Rules from the plan

- `barro-core` knows nothing about MCP, the CLI or the viewer. The viewer only listens to the core's events and is read-only.
- The renderer and the mesher read the SDF graph; they do not know the language.
- An error message says what to fix and where (line and part), with an example or a suggestion.
- The MCP server only writes inside its output folder, whatever file name it is asked for.
- Nothing enters this repository only because the sister project (rig, UV, textures, animation) might need it.
