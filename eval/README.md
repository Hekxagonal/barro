# Agent evaluation

How to run, grade and record a round. The rounds run so far are in [docs/evaluation-log.md](../docs/evaluation-log.md), and what the grades mean is in [rubric.md](rubric.md). Commands are run from the root of the repository.

| File | Is |
| --- | --- |
| [requests-cartoon-2.txt](requests-cartoon-2.txt) | the cartoon test in use |
| [requests-reference.txt](requests-reference.txt) | the test of modelling from a picture, a series of its own; its sheets are in `references/` |
| [requests-cartoon.txt](requests-cartoon.txt) | the first cartoon test, closed: kept because the comparison in the README is on it |
| [requests.txt](requests.txt) | the first list, closed: kept because the shape criterion of phase 3 is defined on it |
| `run.py`, `grade.py`, `compare.py` | run a round, grade it blind, draw the comparison of the README |

`run.py` still takes `requests.txt` when `--requests` is left out: name the list.

## Running and grading

[eval/requests.txt](requests.txt) is a fixed list of things to model. [eval/requests-cartoon-2.txt](requests-cartoon-2.txt) is the short cartoon test in use now (`--requests`); [eval/requests-cartoon.txt](requests-cartoon.txt) is the one before it. `eval/run.py` runs each one in a fresh headless Claude Code session that has only the Barro tools and none of the settings, instruction files or memories of the machine, and `barro eval-report` reads the logs the server leaves (`session.jsonl`): how many scripts ran without error, how many evals a model took, how often it looked at the model, whether it was exported, and the tokens written and the cost. [eval/requests-reference.txt](requests-reference.txt) is the test of modelling from a picture: each line has its turnaround sheet in `eval/references/`, which the session finds in its folder, and the report also says what the agent did with it. Every session is a paid model run.

```
cargo build --release -p barro-mcp -p barro-cli
python eval/run.py --out eval-runs/first --model sonnet --skill --only 1-5
```

`--skill` gives the sessions the skill as extra instructions, `--model opus` changes who models, `--bin <FOLDER>` runs another build of the engine, and `--dry-run` shows the commands without spending anything. Each request gets a folder with the scene, the exported file, the server's log and a picture of the four views, to grade shape side by side between rounds. `eval-runs/` is not versioned: the rounds run so far and what they showed are written down in [docs/evaluation-log.md](../docs/evaluation-log.md).

The counts say how the agent worked, not how good the shape is. For that a person grades the rounds without knowing which is which:

```
python eval/grade.py page --out eval-runs/grades-1 --requests eval/requests-cartoon-2.txt eval-runs/<round> eval-runs/<round>
python eval/grade.py score eval-runs/grades-1
```

The first command opens the [grading page](../README.md#grading-page) on `http://localhost:7781/grade` with every request on it, a row for each: its models in 3D, side by side under letters, in an order that changes with the request. "Send to the agent", once every grade is given, writes `grades.md`; the page keeps what was filled in if it is reloaded. The second one gives the mean of each round. What each grade means is in [eval/rubric.md](rubric.md).

`python eval/grade.py sheet` draws the same comparison as pictures instead, with a `grades.md` to fill in by hand: that is what a model session grades.

## Rules

`eval/run.py` starts paid model sessions: run it only when asked, and say what a round will cost before starting one (about 0.15 to 0.20 USD a session with Sonnet, 0.50 with Opus).

- Build the release binaries first; the script uses `target/release`.
- Keep rounds comparable: the same requests (`--requests eval/requests-cartoon-2.txt` now, where 1, 2, 3 and 6 always run and the two dragons and the two wizards, 4, 5, 7 and 8, are optional: ask the user before each round which of those to run; `eval/requests-cartoon.txt` up to the fourth cartoon round, `--only 1-4` in the first one and `--only 1-5` from the second on; `--only 1-5` of `eval/requests.txt` up to the `manual` rounds), the same model and `--skill`, one new folder per round under `eval-runs/`. That folder is not versioned, so write the numbers of a round into `docs/evaluation-log.md`.
- Modelling from a picture is a series of its own: `--requests eval/requests-reference.txt`, where each line carries its sheet and the true views, `--only 1-4` always and the wizard (5) only when the user says so. Do not compare its grades with the cartoon rounds. `barro eval-report` adds, for these sessions, whether a set was made, whether the views were named as listed, how often `match` was asked and the overlap of the model that was left.
- To compare with an older engine, build that commit in a separate worktree and run the current `eval/run.py` with `--bin <worktree>/target/release`, so that both rounds use the same prompt and the same isolation. An older engine does not know newer operations: give it a skill that fits with `--skill <file>`. To measure the engine alone, port changes of instructions (the server's `INTRO`, what `inspect` and `export` answer, the skill) to the worktree first. Remove the worktree afterwards.
- The sessions are isolated (`ISOLATION` in `eval/run.py`): no settings, `CLAUDE.md`, `AGENTS.md`, plugins, memory or built-in tools. Keep it that way; rounds up to `phase3-opus` were not isolated, so do not compare new rounds with them.
- The report counts; it does not grade. Shape is graded by a person, on the grading page: `python eval/grade.py page --out eval-runs/<name> --requests <file> <round> <round>` starts `barro-mcp --viewer`, shows every request on one page, a row for each with its models in 3D under letters, in an order that changes with the request, and writes `grades.md` when the person sends with every grade given; give the person the address it prints, and read the grades with `score` when it ends. Keep listening the whole time the person grades: start the command as a background task of your own tools, the kind that tells you when it ends, never detached with `&` or in another terminal, and answer the person as soon as it ends. The server of the page closes when the grades are written, so a person left without an answer sends again and gets an error. The same goes for the `grade` tool called directly: after putting models up, call it again without `models` and keep calling until the answer comes. `sheet` still draws the same rounds as pictures, for a model session that grades; when a person fills that page and does not read English, translate it and keep the headings `## <request>`, the letters and the order of the columns. `eval/rubric.md` says what the grades mean: give it, whole, to whoever grades, a person or a model session, and do not compare grades given with another rubric. Do not fill it in yourself, and do not tell the person which letter is which round before they finish.
- After every round, write it into `docs/evaluation-log.md`, which has all of them, and update `docs/status.md` when it closes or opens an item.
- Always ask the user before updating the comparison (the two sheets and "Rounds compared" in the README): say which round would go in and which one it would replace, and wait for a yes. Then:
  1. if the round has a comparable pair (same requests and `--skill`, with only the model or only the engine different), add it to `ROUNDS` and to the pairs at the end of `eval/compare.py`, replacing the round it supersedes, and run `python eval/compare.py`. It costs nothing: it only reads rounds already run;
  2. look at both sheets (`docs/img/eval-models.png` and `docs/img/eval-engines.png`), then update the table and the conclusions under "Rounds compared" in the README. Take the numbers from `barro eval-report`, and rewrite a conclusion that no longer holds instead of adding one beside it.
- A comparison sheet never has more than 5 rows (one row is one request). When a round covers more requests, ask the user which 5 to show; the numbers of the whole round still go into `docs/evaluation-log.md`.
- The rounds live only on the machine that ran them. If a folder that `eval/compare.py` names is missing, keep the sheets as they are and say so; do not run a paid round to get it back.
