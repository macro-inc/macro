---
pr: 10723
title: "fix(infra): let agent-harness-service write its agent git repos"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
severity: internal
source: backfilled
---

# fix(infra): let agent-harness-service write its agent git repos

[#10723](https://github.com/macro-inc/macro/pull/10723), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Inviting an agent teammate on dev fails with "Couldn't set up the agent's workspace". Datadog (dev AHS, `agent git request failed`, `crates/agent_git/src/domain/service.rs:88`) shows `create staging directory` at `/data/agent-git/.staging-<id>/work` failing with `PermissionDenied`.

The repos access point maps every client to uid/gid 0, the container's user. With IAM authorization, EFS squashes root unless the caller has `elasticfilesystem:ClientRootAccess`. Neither the task role's policy nor the file system policy grants it, so writes land as nobody on the root-owned 0755 `/agent-git`.

## Fix

Grant `elasticfilesystem:ClientRootAccess` in both policies. They stay scoped to the task role and the access point, so root is confined to `/agent-git`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
