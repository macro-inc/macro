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
source: enriched
---

# fix(local): fix fusion auth env on worktrees

[#3048](https://github.com/macro-inc/macro/pull/3048), merged 2026-05-04.

## Symptom

The local auth stack could not run across multiple worktrees without worktree-specific
setup.

## Root cause

FusionAuth's local environment lived in a worktree-specific file and database volumes
were declared as Compose-managed local volumes.

## Fix

`infra/stacks/fusionauth-instance/docker-compose.yml` accepts the optional environment
file and uses shared volumes. The root and FusionAuth justfiles set up the missing
environment and volumes, and `docker-compose-databases.yml` uses external volumes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1226](https://github.com/macro-inc/macro/pull/1226): Also changes how local data volumes persist.
