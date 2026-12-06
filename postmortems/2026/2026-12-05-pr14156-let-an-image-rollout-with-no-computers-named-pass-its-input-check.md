---
pr: 14156
title: "fix(ci): let an image rollout with no computers named pass its input check"
date: 2026-12-05
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/firecracker_image_rollout_validate.sh"
severity: ci
source: written
---

# fix(ci): let an image rollout with no computers named pass its input check

[#14156](https://github.com/macro-inc/macro/pull/14156), merged 2026-12-05.

## Symptom

A dev Firecracker image rollout dispatched with `computers` empty failed in
`Validate the inputs` with `count: unbound variable`, before building anything.

## Root cause

The input check's last line prints `$count`, which it set only inside the branch
for named computers. #14144 made an empty `computers` mean every agent computer
but left the print as it was, and the script runs under `set -u`.

## Fix

The count starts as "every agent" and becomes the number when computers are named.

## How it was found

The first dispatch with no computers named, for an image rollout on dev.

## Prevention

None added: the validate script runs `git fetch` against `origin` and has no
test harness; the run script's tests already cover an empty computer list.

## Prior art

- #14144 added the empty-means-every-computer input this check missed.
