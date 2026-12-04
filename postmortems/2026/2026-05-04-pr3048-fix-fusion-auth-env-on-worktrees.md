---
pr: 3048
title: "fix(local): fix fusion auth env on worktrees"
date: 2026-05-04
area: "local"
crates: []
paths:
  - "docker-compose-databases.yml"
  - "infra/stacks/fusionauth-instance/docker-compose.yml"
  - "infra/stacks/fusionauth-instance/justfile"
  - "justfile"
severity: user-facing
source: backfilled
---

# fix(local): fix fusion auth env on worktrees

[#3048](https://github.com/macro-inc/macro/pull/3048), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fusion auth env in infra folder was worktree specific, preventing running locally in multiple worktrees.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
