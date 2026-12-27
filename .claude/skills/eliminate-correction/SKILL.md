---
name: eliminate-correction
description: "Turn a maintainer correction, post-mortem, or recurring bug class into permanent repo enforcement. Climb architecture and data structures first, lint or CI second, a rule or skill third, with human review only as the unsolved residue. Use whenever a maintainer corrects an agent, during post-mortems, or when auditing repeated mistakes."
---

# Eliminate a correction

A correction is evidence that the repo invited the mistake. Fix the instance, then classify the mistake class and move its prevention as high up the ladder as it can go. Assume the next agent sees only nearby files, copies the nearest example, and takes the shortest path that typechecks.

Your codebase is a form of memory too. A constraint encoded in types, architecture, lint, or tests does not depend on an agent remembering prose.

## Ladder

Try the rungs in order. Choose the highest rung that expresses the real constraint; do not drop to prose because it is easier. Classify at the first wrong state: if it can be made unconstructible, use rung 1; if a machine can recognize it, use rung 2; if it needs judgment, use rung 3; if only a reviewer can catch it, use rung 4.

### 1. Architecture or data structures

Make the wrong state unrepresentable, or make it impossible to carry across a boundary. inkling homes:

- `packages/contracts/src/`: canonical schemas, tagged ADTs, branded primitives, and RPC or command registries when renderer, desktop, library, workers, or external programs must agree.
- `packages/library/src/`: shared transaction and outbox helpers when the failure is partial writes, duplicate work, lease ownership, asset-path containment, or storage invariants.
- `apps/renderer/src/library/`: pure projections and state machines when the failure is derived UI state, card-kind treatment, filtering, ordering, or synchronization.

Prefer one source of truth, exhaustive variants, parsing untrusted input once at a boundary, deriving state instead of mirroring it, and deleting the old path. Do not add a parallel abstraction.

### 2. Lint or CI

If the wrong shape can still be written but can be recognized mechanically, make CI reject it. inkling homes:

- `tools/oxlint-plugin/rules/`: a new `inkling/<rule>` for syntax, imports, or local invariants; cover it in `tools/oxlint-plugin/rules.test.ts` and enable it in `.oxlintrc.json`.
- `no-restricted-imports` overrides in `.oxlintrc.json`: an import one app or package must never make.
- `tools/repo/boundaries.test.ts`: dependency edges lint cannot express, such as cross-package relative imports, allowlists and type-only exceptions.
- `tools/repo/tracked-files.ts`: files and content that must never be committed.
- Focused regression tests beside the code that failed: behavior, data, migration, extraction, sanitizer, queue, lease, ordering, race, or protocol bugs.
- `tools/repo/check-changed.ts`: wire the check into the pre-push fast path when it should run for changed files.
- `tools/dev/verify-inkling.test.ts`: harness invariants, including keeping `.agents/skills` and `.claude/skills` synchronized.
- `.github/workflows/checks.yml`: only CI wiring that cannot live in one of the places above.

Add a row or assertion to an existing test before a new `it`, at the lowest layer that fails. The failure message must name the correct replacement. Prove the check fails on the old shape, not just that it passes now.

### 3. Skill or rule

Use prose only for judgment, sequencing, or context machinery cannot express.

- `AGENTS.md` holds durable repo-wide rules.
- `.agents/skills/<name>/SKILL.md` holds a repeatable procedure; copy it byte-for-byte to `.claude/skills/<name>/SKILL.md`.

Write the trigger, decision procedure, exact repo paths, verification, and report shape. No generic advice.

### 4. Human review

If only a person can catch it, the correction is not eliminated. Say that plainly and treat it as residual risk; do not dress up review as enforcement.

## Procedure

1. **Name the class.** State the correction in one sentence. For an audit, read recent commits, reverts, review comments, `AGENTS.md`, skills, and comments that explain workarounds; group repeats by their first wrong state, not their symptom. Fix the instance first if it is still broken.
2. **Find the first wrong state.** Trace backward to the first place the bad value, dependency, ordering, or duplicated fact could be introduced. Do not classify from the symptom.
3. **Try rung 1.** Ask what contract, ADT, registry, shared transaction or outbox helper, or pure projection would make that state impossible. Implement it when the constraint is real, even if it means deleting the old path.
4. **Try rung 2 for what remains.** Choose the narrowest lint rule, boundary test, regression test, changed-file hook, or CI wiring that rejects the bad shape. Implement it with its own focused test.
5. **Drop to rung 3 only for judgment.** Add the shortest durable rule or a synced skill. If part of the prose is mechanical, split that part out and move it higher.
6. **Call rung 4 residual risk.** When review is the only net, say exactly what remains uneliminated.
7. **Prune obsolete prose.** When a rule moves from rung 3 to rung 1 or 2, remove or narrow the sentences it replaces in `AGENTS.md`, docs, and skills. Do not keep a duplicate "remember to" for something CI now proves.
8. **Verify and report.** Run the focused check, then the smallest repo check that covers it. Report the original failure, first wrong state, rung reached, files changed, proof the old shape fails, prose pruned, and residual risk.

## Repo examples

- A process opens SQLite outside the library process: first try the RPC or contract shape that makes the direct dependency unnecessary; otherwise reject the import with `no-restricted-imports` for that app in `.oxlintrc.json`.
- A test sleeps instead of waiting for a job drain: write the regression around the real signal, then let `inkling/no-test-sleep` reject the class.
- A machine-specific absolute path reaches committed source: `tools/repo/tracked-files.ts` is the class-level guard; prose keeps only the cases it cannot see.
- Two processes need the same item shape: put the canonical schema in `packages/contracts/src/` instead of documenting that they must agree.

## Guardrails

- Do not add architecture for a one-off typo, or prose for something types or tests already prove.
- Do not duplicate an invariant across several places. Keep one source of truth and point to it.
- Do not write a lint rule or test that mirrors the current implementation; it must reject the incorrect shape.
- If a maintainer correction conflicts with `AGENTS.md`, surface the conflict instead of silently choosing one.
