# WorkManager — GitHub Copilot instructions

These instructions apply to all work in this repository.

Before every task, read and follow the repository root `AGENTS.md`,
`docs/development/DEVELOPMENT_PHILOSOPHY.md` and
`docs/development/DEVELOPMENT_PLAN.md`. The plan defines the current V1
M0–M6 stage, task IDs, dependencies and delivery order. The project is a
personal-use Windows application, not a commercial SaaS product. Implement only
the user's confirmed requirements using the smallest complete solution.
Do not complicate simple personal-software tasks or add unnecessary code, abstractions, workflows, or tests. Preserve necessary data integrity, security validation, error handling, and explicitly requested behavior.

Never merge any pull request. On 2026-11-30 the user accepted the residual
P2-01 risk and waived that merge block. Server-side history is not cleaned.
This branch keeps its recorded T1-03 facts: the independent-audit gate was
waived on 2026-11-27 (that waiver is not an audit pass) and user acceptance
passed on 2026-11-27. PR #8 still needs explicit user authorization. Do not
bypass those requirements with cherry-picks, replacement PRs, force-pushes,
stacked branches, history rewrites, or backup deletion.

For every code task, actually load and follow both:
- Ponytail: https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md
- Matt Pocock Implement: https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md

Use task-specific Matt Pocock skills only when relevant. Do not add speculative
features, abstractions, dependencies, frameworks, or exhaustive tests. Never
cut data integrity, security, trust-boundary validation, necessary error
handling, or user-requested behavior. If upstream skills cannot be read, say so.
