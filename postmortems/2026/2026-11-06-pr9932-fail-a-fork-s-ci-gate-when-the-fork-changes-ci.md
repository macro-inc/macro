---
pr: 9932
title: "fix(ci): fail a fork's CI gate when the fork changes CI workflows"
date: 2026-11-06
area: "ci"
crates: []
paths:
  - ".agents/skills/run-ci/SKILL.md"
  - ".github/workflows/ci-gate-fork.yml"
  - ".github/workflows/ci-gate-reminder.yml"
  - ".github/workflows/pr-ci.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_fork.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.ts"
severity: ci
source: backfilled
---

# fix(ci): fail a fork's CI gate when the fork changes CI workflows

[#9932](https://github.com/macro-inc/macro/pull/9932), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

A fork PR's `PR CI` run uses the workflow files of its merge commit, so the
fork's own copies. A fork could rewrite `pr-ci.yml` so its `Start` and `CI gate`
jobs pass trivially; once a maintainer added `run-ci`, the trusted `CI Gate for
Forks` step copied those conclusions into `CI gate` success. `workflow_run` also
matches by workflow name, so any fork file named `PR CI` triggered the report.

## Fix

Both trusted fork steps compare Git tree SHAs, not file lists, so they have no
file-count limit and a deleted or added path still counts:

```
fork head ──compare──▶ merge base with main
   │                         │
   ├ tree(.github)           ├ tree(.github)
   └ tree(tooling/xtask/crates/xtask_workflows)
                              └ tree(tooling/xtask/crates/xtask_workflows)
any differs ─▶ CI gate failure "fork changes CI workflows: ..."
```

If the fork left both trees alone, the merge commit's workflows are `main`'s,
so the run's job conclusions can be trusted. A failed API call throws before
any success is posted, so the gate fails closed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts`

## Prior art

_not recorded_
