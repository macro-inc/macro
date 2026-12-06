---
pr: 8327
title: "fix(routines): move routines and agents off retired claude models"
date: 2026-10-20
area: "routines"
crates:
  - "macro_db_client"
paths:
  - ".agents/skills/upgrade-model/SKILL.md"
  - "crates/macro_db_client/migrations/20261019221542_upgrade_retired_claude_models.sql"
severity: user-facing
source: enriched
---

# fix(routines): move routines and agents off retired claude models

[#8327](https://github.com/macro-inc/macro/pull/8327), merged 2026-10-20.

## Symptom

Existing routines and in-memory agent sessions continued to request retired models.

## Root cause

The saved model ID was a literal chosen at creation, with no migration or runtime fallback. Paid plans bypassed the catalog check.

## Fix

`20261019221542_upgrade_retired_claude_models.sql` maps retired stored model IDs to the current model in the same tier. The `upgrade-model` skill now documents moving stored model selections during upgrades.

## How it was found

Request traces showed old model calls coming from sessions started by scheduled routines.

## Prevention

No new regression test added.

## Prior art

None found.
