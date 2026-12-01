# WorkManager mandatory project rules

These rules apply to every Cline task in this repository.

Read and obey `AGENTS.md`,
`docs/development/DEVELOPMENT_PHILOSOPHY.md` and
`docs/development/DEVELOPMENT_PLAN.md` (the V1 M0–M6 stage, task IDs and
dependencies) before starting. WorkManager is a personal-use Windows
application, not a commercial product. Build only the smallest complete
solution for the user's confirmed needs.

For every code task, actually read and follow:
- Ponytail: https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md
- Matt Pocock Implement: https://github.com/mattpocock/skills/blob/main/skills/engineering/implement/SKILL.md

Do not add speculative features, abstractions, dependencies, frameworks, or
tests for hypothetical cases. Never sacrifice data integrity, security,
trust-boundary validation, necessary error handling, or requested behavior.
Report any skill that could not be loaded.

Never merge any pull request yourself. PR #8 may be merged only after its
independent audit passes, user acceptance passes, and the user explicitly
authorizes the merge. The P2-01 residual risk has been accepted; server-side
history cleanup has not been completed and is no longer a merge gate. Do not
bypass the required audit, user acceptance, or explicit authorization with
cherry-picks, replacement PRs, force-pushes, or stacked branches.
