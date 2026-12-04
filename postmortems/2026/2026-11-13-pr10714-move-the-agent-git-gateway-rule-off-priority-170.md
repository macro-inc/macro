---
pr: 10714
title: "fix(infra): move the agent git gateway rule off priority 170"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/packages/shared/src/gateway_priorities.ts"
severity: internal
source: enriched
---

# fix(infra): move the agent git gateway rule off priority 170

[#10714](https://github.com/macro-inc/macro/pull/10714), merged 2026-11-13.

## Symptom

The development agent harness deploy failed with `PriorityInUse` for listener priority 170.

## Root cause

The agent Git gateway and an already deployed development route both used priority 170.

## Fix

`gateway_priorities.ts` assigns priority 180 to the agent Git gateway. This lets both rules coexist on the listener.

## How it was found

The Deploy on Push job reported the occupied priority.

## Prevention

No new regression test added.

## Prior art

- [#10283](https://github.com/macro-inc/macro/pull/10283): assigned the colliding priority to the Git gateway.
- [#10662](https://github.com/macro-inc/macro/pull/10662): deployed the other rule using priority 170.
