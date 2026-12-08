---
pr: 11331
title: "fix(computers): no finish-setup prompts for computers already set up"
date: 2026-11-19
area: "computers"
crates:
  - "hosted_runtimes"
  - "macro_db_client"
  - "team_agents"
  - "web"
paths:
  - "apps/web/src/features/notifications/computer-setup-toast.ts"
  - "apps/web/src/features/settings/computers/primitives/setup-notice.test.ts"
  - "apps/web/src/features/settings/computers/primitives/setup-notice.ts"
  - "apps/web/src/features/settings/computers/views/computer-buy-flow.tsx"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/test/first_start.rs"
  - "crates/macro_db_client/migrations/20261118214813_agent_computers_setup_completed.sql"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(computers): no finish-setup prompts for computers already set up

[#11331](https://github.com/macro-inc/macro/pull/11331), merged 2026-11-19.

## Symptom

Settings could offer setup for an agent teammate's already configured computer. Buy Now could also show a finish-setup notice over its Ready screen.

## Root cause

The agent online flow did not populate `setup_completed_at`, and the notification ignored the currently open buy dialog.

## Fix

Set setup completion idempotently in `ComputerService::agent_online` and backfill existing computers from first online time. Suppress duplicate ready notices for the computer being purchased.

## How it was found

_not recorded_

## Prevention

Cover ready notices in `setup-notice.test.ts` and online handling in `crates/hosted_runtimes/src/domain/service/test/first_start.rs` and `crates/team_agents/src/domain/service/test.rs`.

## Prior art

None found.
