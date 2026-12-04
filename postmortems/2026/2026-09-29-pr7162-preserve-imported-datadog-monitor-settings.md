---
pr: 7162
title: "fix(infra): preserve imported Datadog monitor settings"
date: 2026-09-29
area: "infra"
crates: []
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/adopted.ts"
  - "infra/stacks/monitoring/monitors/apm.ts"
  - "infra/stacks/monitoring/monitors/rum.ts"
severity: internal
source: backfilled
---

# fix(infra): preserve imported Datadog monitor settings

[#7162](https://github.com/macro-inc/macro/pull/7162), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The first production preview after importing Datadog resources proposed updates to all 35 existing monitors. Preserve partial evaluation windows, keep the existing APM latency monitor in draft, omit log-only options from RUM monitors, and declare the provider's host-delay default explicitly.

The adoption run also normalized only the input/output host-delay field in Pulumi state for 16 monitors where Datadog omits it. Each was verified not to be grouped by host, so that field is ignored by Datadog. State was backed up first; no existing Datadog resource was modified. The README documents the import/refresh and normalization requirements.

Validation: infrastructure TypeScript check, Biome, and `just check` pass. The refreshed production preview showed only two intended AI-editing creates. [Deployment](https://app.pulumi.com/macro-inc/monitoring/prod/updates/4) created both alerts with 37 resources unchanged (including the stack). API comparison verified that all 35 existing monitor definitions and modification timestamps, plus the synthetic definition, remained unchanged. The two new alerts are published, currently OK, and route to `@slack-monitoring`.

Final [refreshed preview](https://app.pulumi.com/macro-inc/monitoring/prod/previews/745b9648-bfed-41f3-9118-77d2c814761f) passed `--expect-no-changes`: 39 unchanged (38 Datadog resources plus the stack).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
