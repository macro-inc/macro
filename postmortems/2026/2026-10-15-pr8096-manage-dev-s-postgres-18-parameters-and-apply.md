---
pr: 8096
title: "fix(macrodb): manage dev's postgres 18 parameters and apply them to the replica"
date: 2026-10-15
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/Pulumi.dev.yaml"
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: backfilled
---

# fix(macrodb): manage dev's postgres 18 parameters and apply them to the replica

[#8096](https://github.com/macro-inc/macro/pull/8096), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

#7961 added `hot_standby_feedback` to the macrodb parameter groups, but it never reached dev's read replica, and Pulumi's dev stack no longer matches what's running.

Dev was upgraded from Postgres 16 to 18.3 by hand on 2026-08-09 (CloudTrail: `ModifyDBInstance` with `engineVersion: 18.3`). That upgrade:

- created `macro-db-parameter-group-dev-pg18` for the primary, a copy of our settings without `jit` or `hot_standby_feedback`;
- left `macro-db-dev-read-replica` on an AWS default group (`default.postgres18-…-upgrade`), so the replica has run with none of our tuning since.

The stack still says engine 16.8 and attaches `macro-db-parameter-group-dev` (postgres16). So a dev `pulumi up` only edits a group neither instance uses: after applying #7961 that way, dev still reported `hot_standby_feedback = off`.

## Fix

Dev is described as it actually runs, using the same pattern prod already uses for its version change:

```
                       before                              after
primary   macro-db-parameter-group-dev-pg18 (manual)   macro-db-parameter-group-dev-pg18 (Pulumi)
replica   default.postgres18-…-upgrade (AWS default)   macro-db-parameter-group-dev-pg18 (Pulumi)
unused    macro-db-parameter-group-dev (postgres16)    kept, protected, family from _legacy config
```

This stack deploys manually. To roll it out on dev:

1. `pulumi refresh --stack macro-inc/dev` so state records 18.3 and the groups AWS reports.
2. `pulumi import aws:rds/parameterGroup:ParameterGroup parameter-group-pg18 macro-db-parameter-group-dev-pg18 --stack macro-inc/dev` to adopt the hand-made group. A `--preview-only` import shows `= 1 to import` with no replacement.
3. `pulumi up --stack macro-inc/dev`. Expected diff:
   - The pg18 group gains `jit = 0` and `hot_standby_feedback = 1` and gets tags.
   - The replica moves to the pg18 group. RDS marks this `pending-reboot`.
   - `tech_lead` tags change from #8094.
   - Boolean parameters show as `on → 1`, because AWS echoes `1`/`0` for what the code writes as `on`/`off`. That noise exists on every group whenever Pulumi refreshes.
4. Reboot `macro-db-dev-read-replica` so it picks up the group (about 1–2 minutes of failed replica reads on dev).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
