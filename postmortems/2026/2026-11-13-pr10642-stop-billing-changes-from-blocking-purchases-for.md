---
pr: 10642
title: "fix(computers): stop billing changes from blocking purchases for minutes"
date: 2026-11-13
area: "computers"
crates:
  - "agent_harness_service"
  - "authentication_service"
  - "hosted_runtimes"
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/setupStep.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/billing.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/service/test/comped.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test.rs"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/outbound/customer_repo/billing.rs"
  - "crates/teams/src/outbound/customer_repo/item_changes.rs"
  - "crates/teams/src/outbound/customer_repo/item_changes/test.rs"
  - "docs/architecture/macro-computers.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/agent_harness_service/src/computers.rs"
  - "services/authentication_service/src/api/swagger/test.rs"
  - "services/authentication_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(computers): stop billing changes from blocking purchases for minutes

[#10642](https://github.com/macro-inc/macro/pull/10642), merged 2026-11-13.

## Symptom

Releasing a computer and immediately buying another could leave the purchase waiting for minutes while it showed Creating the computer.

## Root cause

A removal left a billing mutation pending during a pool timeout. The guard rejected the purchase and also rejected removal retries that used a new idempotency key.

## Fix

Keep one idempotency key for the removal effect and treat storage pool timeouts as deferred work without spending retries. Report the billing setup phase while the purchase waits.

## How it was found

The PR body records reproducing the delay in development by releasing a computer and quickly buying another.

## Prevention

`crates/hosted_runtimes/src/domain/operator/test.rs` adds `a_pool_timeout_never_spends_an_effect_attempt`.

## Prior art

None found.
