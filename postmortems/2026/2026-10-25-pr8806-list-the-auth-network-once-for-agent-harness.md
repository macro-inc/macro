---
pr: 8806
title: "fix(local): list the auth network once for agent_harness_service"
date: 2026-10-25
area: "local"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: enriched
---

# fix(local): list the auth network once for agent_harness_service

[#8806](https://github.com/macro-inc/macro/pull/8806), merged 2026-10-25.

## Symptom

The Rust CI test job failed for changes to `xtask_local` when a test parsed Docker
Compose configuration.

## Root cause

`docker/docker-compose.yml` listed `auth` twice in the agent harness service network
map. Strict YAML parsing rejected the duplicate key.

## Fix

The Compose file removes the duplicate network declaration. The surviving declaration
still connects the harness to the auth network.

## How it was found

The existing `slack_import_worker_is_opt_in` test exposed the strict YAML parse error.

## Prevention

No new regression test added.

## Prior art

- [#8567](https://github.com/macro-inc/macro/pull/8567): Adds one of the duplicate auth network declarations.
- [#8638](https://github.com/macro-inc/macro/pull/8638): Adds the other auth network declaration.
