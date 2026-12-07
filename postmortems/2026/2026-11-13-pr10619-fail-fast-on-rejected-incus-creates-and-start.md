---
pr: 10619
title: "fix(computers): fail fast on rejected Incus creates and start macrod after late enrollment"
date: 2026-11-13
area: "computers"
crates:
  - "agent_harness_service"
  - "hosted_runtimes"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/computerStatus.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/computerStatusFailureReason.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/setupProgress.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/setupProgressStepStartedAt.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/event.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/comped.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/instance_lost.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/telemetry.rs"
  - "crates/hosted_runtimes/src/outbound/configured_fleet.rs"
  - "crates/hosted_runtimes/src/outbound/docker_fleet.rs"
  - "crates/hosted_runtimes/src/outbound/incus_fleet.rs"
  - "crates/hosted_runtimes/src/outbound/incus_fleet/test.rs"
  - "docs/architecture/macro-computers.md"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/_guest.nix"
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/check-enrollment-source"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/agent_harness_service/src/computers/default_agent/test.rs"
severity: user-facing
source: enriched
---

# fix(computers): fail fast on rejected Incus creates and start macrod after late enrollment

[#10619](https://github.com/macro-inc/macro/pull/10619), merged 2026-11-13.

## Symptom

A hosted computer purchase stalled at Creating the Computer. A guest could also enroll after a retry and never start its runtime.

## Root cause

The fleet inherited stateful migration, incompatible with the added local data volume, and retried permanent validation failures. The guest checked for its socket before it was ready and its service ordering did not recover after late enrollment.

## Fix

`incus_fleet.rs` disables stateful migration for created instances and classifies permanent rejections. `operator.rs` fails those effects immediately, and the guest configuration waits for the socket and starts the runtime after enrollment.

## How it was found

A dev purchase reproduced the Incus device validation error and the late-enrollment startup failure.

## Prevention

`crates/hosted_runtimes/src/outbound/incus_fleet/test.rs` and `crates/hosted_runtimes/src/domain/operator/test.rs` cover permanent failures. The `nix/macro-box` VM check covers runtime startup after late enrollment.

## Prior art

None found.
