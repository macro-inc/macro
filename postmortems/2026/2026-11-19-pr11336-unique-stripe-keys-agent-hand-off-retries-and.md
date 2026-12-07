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
source: enriched
---

# fix(computers): unique Stripe keys, agent hand-off retries and change-in-flight retry

[#11336](https://github.com/macro-inc/macro/pull/11336), merged 2026-11-19.

## Symptom

Computer purchases could wait on a failed or pending billing removal, and agent startup could fail after a lost handoff message.

## Root cause

Removal keys could collide across environments sharing a billing account. Purchases waited through billing backoff, and agent handoff used fire-and-forget delivery without capability confirmation.

## Fix

Use distinct billing removal keys and retry queued subscription changes promptly. Retry agent handoff and advertise the apply-agent capability through runtime presence so unsupported runners fail early.

## How it was found

Review and testing on a private stack found the billing and handoff failures.

## Prevention

`crates/agent_harness/src/inbound/runtime_gateway/test.rs` and `outbound/runtime_registry/test.rs` cover runtime capabilities and presence.

## Prior art

- [#11134](https://github.com/macro-inc/macro/pull/11134): It introduced the computer flow under test.
- [#10642](https://github.com/macro-inc/macro/pull/10642): It addressed pending billing changes and idempotent removal retries.
