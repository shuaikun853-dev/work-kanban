# WorkManager mandatory project rules

These rules apply to every Cline task in this repository.

Read and obey `AGENTS.md`,
`docs/development/DEVELOPMENT_PHILOSOPHY.md` and
`docs/development/DEVELOPMENT_PLAN.md` (the V1 M0–M6 stage, task IDs and
dependencies) before starting. WorkManager is a personal-use Windows
application, not a commercial product. Do not complicate simple personal-software tasks;
build only the smallest complete solution for confirmed needs, without unnecessary
code, abstractions, workflows, or tests. Preserve necessary data integrity, security,
error handling, and explicitly requested behavior.

For every code task, actually read and follow:
- Ponytail: https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md
- Matt Pocock Implement: https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md

Do not add speculative features, abstractions, dependencies, frameworks, or
tests for hypothetical cases. Never sacrifice data integrity, security,
trust-boundary validation, necessary error handling, or requested behavior.
Report any skill that could not be loaded.

Never merge any pull request yourself. On 2026-11-30 the user accepted the residual
P2-01 risk and waived that merge block. Server-side history is not cleaned.
This branch keeps its recorded T1-03 facts: the independent-audit gate was waived
on 2026-11-27 (that waiver is not an audit pass) and user acceptance passed on
2026-11-27. PR #8 still needs explicit user authorization. Do not bypass those
requirements with cherry-picks, replacement PRs, force-pushes, stacked branches,
history rewrites, or backup deletion.
