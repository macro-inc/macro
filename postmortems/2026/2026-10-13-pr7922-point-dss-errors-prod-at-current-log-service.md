---
pr: 7922
title: "fix(monitoring): point dss-errors-prod at current log service"
date: 2026-10-13
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/monitors/logs.ts"
severity: internal
source: enriched
---

# fix(monitoring): point dss-errors-prod at current log service

[#7922](https://github.com/macro-inc/macro/pull/7922), merged 2026-10-13.

## Symptom

The production and development DSS error monitors queried obsolete logging service names.

## Root cause

The monitor queries still searched environment-suffixed service names and used `ERROR*` as a text match after logging moved to structured `status` and `env` values.

## Fix

`monitoring/monitors/logs.ts` selects the current service name, environment, and `status:error`. Both queries exclude routine expired-token errors.

## How it was found

Log search found no recent events under the old service name and showed the text pattern would miss the examined incidents.

## Prevention

No new regression test added.

## Prior art

None found.
