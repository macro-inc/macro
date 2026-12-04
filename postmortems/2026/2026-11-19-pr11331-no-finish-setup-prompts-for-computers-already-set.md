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
source: backfilled
---

# fix(computers): no finish-setup prompts for computers already set up

[#11331](https://github.com/macro-inc/macro/pull/11331), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Two places still told the user to finish setting up a computer that was already set up:

- An agent teammate's computer is set up by the teammate flow, but `setup_completed_at` stayed empty. Settings → Machines showed **Finish setup** on it, which opened the person's create-an-agent dialog.
- Buy now finishes setup in its own dialog, but the computer's ready notification still popped "connect your AI and finish setup" over the dialog's Ready screen.

## Fix

- `ComputerService::agent_online` also records setup completion. It is idempotent and keeps the first time, so the list has one source of truth for setup.
- team_agents tells the computer on every agent online report, not just the first, so a computer whose agent was first stamped online by the previous service during rollout catches up on the agent's next report. Only the first report still notifies the inviter and stamps the agent.
- Migration `20261118214813_agent_computers_setup_completed` backfills `setup_completed_at` from `first_online_at` for agents already online.
- The in-app ready notice is skipped while that computer's buy dialog is open (one already up is taken down) and once a fresh read of the team's computer list says its setup is complete. A login change during that read drops the notice. Failure notices are unchanged.
- Service and notice tests, and updates to `crates/hosted_runtimes/AGENTS.md`, `crates/team_agents/AGENTS.md` and `docs/agent-guide/settings.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/computers/primitives/setup-notice.test.ts`

## Prior art

_not recorded_
