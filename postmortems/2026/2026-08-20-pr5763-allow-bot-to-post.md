---
pr: 5763
title: "fix: allow bot to post"
date: 2026-08-20
area: "repo"
crates: []
paths:
  - ".github/workflows/cla.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/cla.rs"
severity: ci
source: enriched
---

# fix: allow bot to post

[#5763](https://github.com/macro-inc/macro/pull/5763), merged 2026-08-20.

## Symptom

The CLA bot could receive HTTP 403 when posting its invitation comment on a pull request.

## Root cause

The workflow granted `pull-requests: read`. The comment call required write permission on the target pull request.

## Fix

Set pull request permission to write in the workflow generator's `cla_job`. Apply the same setting in `.github/workflows/cla.yml`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
