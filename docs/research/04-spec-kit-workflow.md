# Research 4  -  Using GitHub Spec Kit

## What Spec Kit is (2026 state)

GitHub Spec Kit (`github/spec-kit`) is an open toolkit for spec-driven development. It has three independent entry points:

| Need | Process | Outcome |
| --- | --- | --- |
| Build a feature or app | Spec-Driven Development | specification → plan → tasks → code |
| Diagnose broken behaviour | Bug fixing (extension `bug`) | assessed cause, scoped fix, verification |
| Decide whether an idea deserves investment | Idea assessment (extension `assess`) | go / clarify / kill decision with documents |

For the current research stage, the **Idea assessment** path is the closest fit:

```
specify extension add assess
/speckit-assess-intake "<idea>" slug=...
/speckit-assess-research slug=...
/speckit-assess-define slug=...
/speckit-assess-shape slug=...
/speckit-assess-decide slug=...
```

Artifacts land in `.specify/assessments/<slug>/`.

## Standard installation

```bash
uv tool install specify-cli
specify init pakhsh --integration opencode
cd pakhsh
```

Requires Python 3.11+, `uv` and a supported coding agent. OpenCode is among the supported integrations.

## Important finding about OpenCode

There is a known issue in the spec-kit repository: the OpenCode integration uses the `--command` flag with `opencode run`, which was removed in OpenCode v2 (`#4639`). Slash-command execution through the CLI may therefore fail.

Current decision: reproduce the Spec Kit folder layout and Markdown structure manually (`.specify/memory/constitution.md`, `specs/<feature>/spec.md`) so work does not depend on that bug. If requested, the CLI can still be installed and the assessment extension enabled.

## Mapping to this project

| Spec Kit stage | Our state |
| --- | --- |
| constitution | `.specify/memory/constitution.md`  -  written |
| specify | `specs/001-core-player/spec.md`  -  draft |
| plan | design doc in `docs/superpowers/specs/` + next stage |
| tasks | after design approval |
| implement | after a separate approval |

## Process note

The brainstorming workflow requires the design document to be approved before product code is written. That document is in the path above. Until the user approves it, no product code, scaffold, dependency or `Cargo.toml` is created.
