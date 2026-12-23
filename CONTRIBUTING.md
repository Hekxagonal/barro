# Contributing to Barro

Barro is open to contributions: bug reports, documentation, example scenes and code. Everything in the repository is written in English; an issue may also be in Portuguese.

## Before you start

- Find what you need in the [documentation index](docs/README.md).
- Look at "Open items" in [docs/status.md](docs/status.md) for what is missing, and at what the [plan](docs/planejamento.md) leaves out on purpose: rig, UV, textures, materials and animation do not belong here.
- For a bug or a small fix, open a pull request directly. For a new operation, a new tool or a change to the language, open an [issue](https://github.com/Hekxagonal/barro/issues) first: a syntax is only added when it helps agents model, and that is worth settling before the code.

## Reporting a bug

Say what you ran, what you expected and what came out, with the version (`barro --version`), the system, and the smallest scene that shows it. For a shape that comes out wrong, add the picture of `barro run scene.barro --view out.png`.

## Making a change

1. Fork the repository and branch from `main`. You need a recent stable Rust; the evaluation and page scripts also use Python 3 with Pillow.
2. Read [AGENTS.md](AGENTS.md). It is written for agents, but the rules are the same for people, above all "Changes that touch more than one place".
3. Run the checks, which CI runs again on Linux and Windows:

   ```
   cargo test --workspace
   cargo clippy --workspace --all-targets
   cargo fmt --all --check
   ```

4. Open the pull request against `main`. Say what changes for someone who uses Barro and how you checked it; add a line under "Unreleased" in [CHANGELOG.md](CHANGELOG.md) when a user would notice.

Working with a coding agent is fine. Point it at `AGENTS.md`, read what it wrote before sending it, and answer for it in the review.

## What only the owner does

Releases, tags, publishing to npm, the comparison of rounds in the README and the project page's choice of models. Evaluation rounds are paid model sessions: nobody expects you to run one, and a change that needs one says so in the pull request.

## License

Barro is under the [Apache License 2.0](LICENSE). What you contribute is under the same license.
