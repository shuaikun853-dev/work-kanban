---
trigger: always_on
---

# WorkManager mandatory project rules

Before every task, read and follow the repository root `AGENTS.md`,
`docs/development/DEVELOPMENT_PHILOSOPHY.md` and
`docs/development/DEVELOPMENT_PLAN.md` (the V1 M0–M6 stage, task IDs and
dependencies).
Do not complicate simple personal-software tasks or add unnecessary code, abstractions, workflows, or tests. Preserve necessary data integrity, security validation, error handling, and explicitly requested behavior.

WorkManager is a personal-use Windows application. Implement only confirmed
user requirements with the smallest complete solution. For every code task,
load and follow Ponytail
(https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md)
and Matt Pocock Implement
(https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md).
Do not over-engineer or add speculative features. Do not cut data integrity,
security, trust-boundary validation, necessary error handling, or requested
behavior. If upstream skills cannot be read, report that fact.

Never merge any pull request yourself. On 2026-11-30 the user accepted the residual
P2-01 risk and waived that merge block. Server-side history is not cleaned.
This branch keeps its recorded T1-03 facts: the independent-audit gate was waived
on 2026-11-27 (that waiver is not an audit pass) and user acceptance passed on
2026-11-27. PR #8 still needs explicit user authorization. Do not bypass those
requirements with cherry-picks, replacement PRs, force-pushes, stacked branches,
history rewrites, or backup deletion.
