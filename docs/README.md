# Documentation index

Start here. Every document of the repository is listed below with what it answers, so that a person or an agent opens only the ones the task needs. A new document gets a line here in the same change; one that is moved or removed leaves this page too.

## By task

| You are going to | Read | Then, if needed |
| --- | --- | --- |
| do anything in this repository | [AGENTS.md](../AGENTS.md) (rules and checks), [status.md](status.md) (what is done and what is open) | [CONTRIBUTING.md](../CONTRIBUTING.md) |
| install or use Barro | [README.md](../README.md) | [npm/README.md](../npm/README.md) |
| pick something to work on | "Open items" in [status.md](status.md) | [CONTRIBUTING.md](../CONTRIBUTING.md) |
| write or read a scene | [spec.md](../crates/barro-lang/spec.md) | [language.md](language.md), [examples/](../examples) |
| change the language | [spec.md](../crates/barro-lang/spec.md), [language.md](language.md), [SKILL.md](../skills/barro/SKILL.md) | the design of the last addition to `blend`, [k-mode-plan.md](k-mode-plan.md) |
| change how the field is computed | "Changes that touch more than one place" in [AGENTS.md](../AGENTS.md) | [evaluation-log.md](evaluation-log.md), on why the joins, sweeps and strokes are as they are |
| change the MCP server or its tools | "With an agent (MCP)" in [README.md](../README.md#with-an-agent-mcp), [SKILL.md](../skills/barro/SKILL.md) | [reference-image-plan.md](reference-image-plan.md), for `reference` and `match` |
| change the viewer or the grading page | "Live viewer" and "Grading page" in [README.md](../README.md#live-viewer) | "The grading page" in [status.md](status.md) |
| run, grade or compare an evaluation round | [eval/README.md](../eval/README.md), [rubric.md](../eval/rubric.md) | [evaluation-log.md](evaluation-log.md) |
| change the project page | "Project page" in [README.md](../README.md#project-page) | |
| prepare a release | "Releasing" in [README.md](../README.md#releasing), [CHANGELOG.md](../CHANGELOG.md) | "Phase 4" in [status.md](status.md) |

## By kind

**Current: kept true at every change**

| Document | Answers |
| --- | --- |
| [README.md](../README.md) | What Barro is, how to install it and use it, what each crate does |
| [AGENTS.md](../AGENTS.md) | The rules for whoever changes the code, agents above all |
| [CONTRIBUTING.md](../CONTRIBUTING.md) | How to propose a change, for people from outside |
| [CHANGELOG.md](../CHANGELOG.md) | What changed for someone who uses Barro |
| [status.md](status.md) | Where each phase stands and what is open |
| [spec.md](../crates/barro-lang/spec.md) | The language, as agents read it; tests build its examples |
| [language.md](language.md) | Every parameter with its default and limit, for people |
| [SKILL.md](../skills/barro/SKILL.md) | How an agent should model: the workflow, recipes and proportions |
| [eval/README.md](../eval/README.md) | How to run, grade and record an evaluation round |
| [rubric.md](../eval/rubric.md) | What the grades from 1 to 5 mean |
| [npm/README.md](../npm/README.md) | The npm package, as its page on npm shows it |

**Record: added to, not rewritten**

| Document | Answers |
| --- | --- |
| [evaluation-log.md](evaluation-log.md) | Every evaluation round, with numbers, grades and what changed because of it |

**Plans: what was intended, on the day it was written**

Where a plan and the code disagree, the code and [status.md](status.md) are right.

| Document | State |
| --- | --- |
| [planejamento.md](planejamento.md) | The plan of the whole project, in Portuguese. Phases 0 to 3 are built and phase 4 has begun; what departs from it is in [status.md](status.md) |
| [k-mode-plan.md](k-mode-plan.md) | Built: a fillet with its own `k` at each point |
| [reference-image-plan.md](reference-image-plan.md) | Built: modelling from a picture. Its "Left out" and "Open risks" still hold |
