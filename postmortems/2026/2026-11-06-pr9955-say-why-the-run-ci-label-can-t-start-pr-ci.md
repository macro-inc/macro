---
pr: 9955
title: "fix(ci): say why the run-ci label can't start PR CI"
date: 2026-11-06
area: "ci"
crates: []
paths:
  - ".agents/skills/run-ci/SKILL.md"
  - ".github/workflows/ci-gate-fork.yml"
  - ".github/workflows/ci-gate-label.yml"
  - ".github/workflows/ci-gate-reminder.yml"
  - ".github/workflows/export-ci-telemetry.yml"
  - ".github/workflows/pr-ci.yml"
  - "docs/development/ci.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_fork.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ci_gate_label.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/export_ci_telemetry.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.ts"
severity: ci
source: backfilled
---

# fix(ci): say why the run-ci label can't start PR CI

[#9955](https://github.com/macro-inc/macro/pull/9955), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

`pull_request` runs take their workflow files from the PR's merge commit with
`main`. GitHub rebuilds that commit when the PR is pushed, not when `main` moves,
and makes none while the PR conflicts. On a PR last pushed before `PR CI`
existed, or on a conflicting one, adding `run-ci` started nothing and left no
explanation. Of 248 open PRs into `main`, 67 had a merge commit without
`pr-ci.yml`, even after GitHub reported them mergeable, and 150 had no merge
commit.

## Fix

```
label run-ci ─┬─ pull_request        → PR CI (only if the merge commit has pr-ci.yml)
              └─ pull_request_target → CI Gate Label Check (always main's copy)
                    mergeable == false            → CI gate failure: conflicts
                    merge commit lacks pr-ci.yml  → CI gate failure: predates PR CI
                    either way, remove the label so adding it again fires
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_gate.test.ts`

## Prior art

_not recorded_
