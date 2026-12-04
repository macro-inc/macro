---
pr: 11336
title: "fix(computers): unique Stripe keys, agent hand-off retries and change-in-flight retry"
date: 2026-11-19
area: "computers"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_runtime_protocol"
  - "authentication_service"
  - "coding_agent_worker"
  - "hosted_runtimes"
  - "macro_db_client"
  - "team_agents"
  - "teams"
paths:
  - "Cargo.lock"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
  - "crates/agent_harness/src/outbound/forward.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_runtime_protocol/Cargo.toml"
  - "crates/agent_runtime_protocol/src/domain/schema/v0.rs"
  - "crates/coding_agent_worker/src/agent_env.rs"
  - "crates/coding_agent_worker/src/agent_env/test.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/outbound/link.rs"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/billing.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/event.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/charging.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/first_start.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/agent.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/data_disk.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/redeploy.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/setup_notice.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/billing.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/service/test/charging.rs"
  - "crates/hosted_runtimes/src/inbound/axum_router.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/macro_db_client/migrations/20261118190000_computer_agent_redeliver.sql"
  - "crates/team_agents/src/domain/models.rs"
  - "crates/team_agents/src/domain/ports.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "crates/team_agents/src/outbound/hosted_runtimes_computers.rs"
  - "crates/team_agents/src/outbound/hosted_runtimes_computers/test.rs"
  - "crates/team_agents/src/outbound/pg_team_agents_repo.rs"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/outbound/customer_repo/item_changes.rs"
  - "crates/teams/src/outbound/customer_repo/item_changes/test.rs"
  - "docs/architecture/macro-computers.md"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "infra/stacks/monitoring/monitors/computers.ts"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/computers.rs"
  - "services/agent_harness_service/src/computers/agent_enrollment.rs"
  - "services/agent_harness_service/src/computers/agent_enrollment/test.rs"
  - "services/agent_harness_service/src/computers/presence/test.rs"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/config/test.rs"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "services/agent_harness_service/src/runtime_commands.rs"
  - "services/agent_harness_service/src/runtime_commands/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/config/test.rs"
  - "services/authentication_service/src/outbound/computer_billing.rs"
  - "services/authentication_service/src/outbound/computer_billing/test.rs"
  - "services/authentication_service/src/server.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
severity: user-facing
source: backfilled
---

# fix(computers): unique Stripe keys, agent hand-off retries and change-in-flight retry

[#11336](https://github.com/macro-inc/macro/pull/11336), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Follow-ups to the Firecracker computers change (#11134), found in review and in testing on a private stack:

- A computer's Stripe item removal was keyed by its effect id, and effect ids come from each database's own sequence. Two environments on one Stripe account (local, private and dev stacks) could send the same key with other parameters. Stripe refused it (`400 idempotency_error`), the change stayed pending, and every later change on the team's subscription waited on it.
- A charge queued behind another subscription change waited out the billing backoff (30 s, doubling). A release followed by a buy waited 464 s for its payment.
- The agent hand-off went over a fire-and-forget bus. One lost message could fail an agent's start, and two failures in a row released and refunded the computer.
- An agent computer whose macrod can't take the `ApplyAgent` message waited out the full start deadline before failing.

## Fix

```
macrod dials ── x-macro-runtime-accepts: agents-changed,apply-agent
                     │
          harness presence ── RuntimeAccepts { apply_agent }
                     │
   operator.macrod_connected(harness, apply_agent)
        ├── apply-agent ─────► MacrodConnected ─► DeliverAgent (+ AgentRedeliver every 20 s until online)
        └── no apply-agent ──► MacrodConnectedWithoutAgentHandOff ─► Failure::AgentUnsupported, pages

billing worker: Charge ── Stripe 409 (change in flight) ── BillingError::ChangeInFlight
                     └── defer_effect(now + 5 s), no attempt spent
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
