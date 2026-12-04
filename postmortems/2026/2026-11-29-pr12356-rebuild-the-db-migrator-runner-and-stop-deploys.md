---
pr: 12356
title: "fix(ci): rebuild the db-migrator runner and stop deploys waiting on it silently"
date: 2026-11-29
area: "ci"
crates: []
paths:
  - ".github/actions/check-macro-db-migrations/check-migrations-applied.sh"
  - ".github/actions/migrate-cloud-storage-db/action.yml"
  - ".github/workflows/deploy_all_services.yml"
  - "docs/development/infrastructure.md"
  - "docs/runbooks/db-migrator-runner.md"
  - "docs/runbooks/stripe-event-inbox.md"
  - "infra/stacks/github-runners/AGENTS.md"
  - "infra/stacks/github-runners/CLAUDE.md"
  - "infra/stacks/github-runners/Pulumi.dev.yaml"
  - "infra/stacks/github-runners/index.ts"
  - "infra/stacks/github-runners/runner.ts"
  - "infra/stacks/github-runners/user-data.sh"
  - "tooling/xtask/crates/xtask_workflows/checks.lock"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/migrate_cloud_storage_db/run_migrations.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/migration_runner_watchdog.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/migration_runner_watchdog.ts"
severity: ci
source: backfilled
---

# fix(ci): rebuild the db-migrator runner and stop deploys waiting on it silently

[#12356](https://github.com/macro-inc/macro/pull/12356), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Dev had no successful deploy from 2026-11-25 until the runner was rebooted on
2026-11-27, and nothing reported it.

Every MacroDB migration, dev and prod, runs on one self-hosted runner in the
VPC (label `db-migrator`). It was a hand-made 1 GiB instance outside any stack.
A rollout job compiled Rust on it, it ran out of memory and stopped answering.
A self-hosted job with no runner to take it waits in the queue for a day, so
each deploy's "Run Database Migrations" sat queued, with no error, until the
hourly `cancel_stuck_cloud_storage_deploys.yml` cancelled the run after 90
minutes. Nothing restarted the runner process or the instance.

## Fix

```
deploy_all_services.yml
  builds ──┬─> Run Database Migrations (db-migrator) ──> deploy services
           └─> Wait for the migration runner (Namespace, actions: write)
                 every minute: has a runner taken the migration?
                   yes ──────────────────────────────────> pass
                   no, after 20 min ──> other jobs of the run started or queued?
                                          yes: wait for them, up to 30 min
                                        read the migration job alone again
                                          taken meanwhile ─> pass
                                          still queued ───> cancel the run, then
                                                            fail: "Migration
                                                            runner unavailable"
                                                            (annotation + summary,
                                                            linking the runbook)
```

The runner itself is now defined in `infra/stacks/github-runners`, sized so a
job's memory cannot take the machine down, and it recovers by itself.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/migration_runner_watchdog.test.ts`

## Prior art

_not recorded_
