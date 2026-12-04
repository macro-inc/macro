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
source: backfilled
---

# fix(computers): fail fast on rejected Incus creates and start macrod after late enrollment

[#10619](https://github.com/macro-inc/macro/pull/10619), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A computer purchase on the dev host hung on "Creating the computer (1 of 3)", for two reasons:

1. Every Incus create failed with `Failed add validation for device "data": Only additional disks coming from a shared storage pool are supported with migration.stateful=true`. The host's `macro-box` profile had `migration.stateful=true` (not from the Nix preseed, which never set it), the pool is local ZFS, and the fleet attaches a separate data volume. The fleet effect retried this validation error with backoff for minutes instead of failing.
2. In the guest, `check-enrollment-source` ran before incus-agent had created `/dev/incus/sock` and failed. `macrod.service` had `Requires=macrod-enroll.service`, so its start failed for good. The enroll retry succeeded 10 s later, but nothing started macrod: `OnSuccess=` never fires for a `RemainAfterExit` oneshot, because the unit goes active, not inactive.

## Fix

```
fleet effect fails
  is_missing   -> InstanceLost (reprovision)       unchanged
  is_permanent -> EffectFailed now -> Failed + page   new
  otherwise    -> retry with backoff, then EffectFailed
```

- **Stateful migration:** `IncusFleet` sets `migration.stateful=false` on every instance, which overrides the profile. Nothing needs stateful migration: stop is always a cold shutdown and the core has no suspend. So there is no capability to report or degrade, and `nix/hosts` needs no change.
- **Fail fast:** `FleetError::is_permanent` covers Incus 4xx rejections (except 408/409/423/425/429) and operations whose error says they failed validation. Transport errors, 5xx, timeouts and other operation failures keep retrying.
- **Guest:** the check waits up to 60 s for the socket. macrod `Wants` the enroll unit, and the enroll unit's `ExecStartPost` runs `systemctl --no-block start macrod`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `nix/macro-box/_vm-test.nix`

## Prior art

_not recorded_
