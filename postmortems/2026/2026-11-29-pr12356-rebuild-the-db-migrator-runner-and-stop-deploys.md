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
source: enriched
---

# fix(ci): rebuild the db-migrator runner and stop deploys waiting on it silently

[#12356](https://github.com/macro-inc/macro/pull/12356), merged 2026-11-29.

## Symptom

Development deployments stopped for two days while waiting for their database migration job.

## Root cause

The single self-hosted database runner ran out of memory during a Rust build. Migration jobs stayed queued without a runner until the stuck-deploy cancellation workflow stopped them.

## Fix

The change rebuilds the runner with managed infrastructure and uses the installed `sqlx` binary instead of building on the runner. `.github/workflows/deploy_all_services.yml` adds a watchdog for stuck migration jobs.

## How it was found

Deploy history showed migration jobs queued until cancellation and deployments resuming after the runner rebooted.

## Prevention

`deploy_all_services/test.rs` and `scripts/migration_runner_watchdog.test.ts` cover the workflow and watchdog.

## Prior art

None found.
