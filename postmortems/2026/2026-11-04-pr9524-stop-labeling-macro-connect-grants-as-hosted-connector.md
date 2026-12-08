---
pr: 9524
title: "fix(connections): stop labeling Macro Connect grants as the hosted connector provider"
date: 2026-11-04
area: "connections"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/capability-row.test.ts"
  - "apps/web/src/features/settings/connections/capability-row.ts"
  - "apps/web/src/features/settings/connections/model.test.ts"
  - "apps/web/src/features/settings/connections/model.ts"
severity: user-facing
source: "written"
---

# fix(connections): stop labeling Macro Connect grants as the hosted connector provider

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#9524](https://github.com/macro-inc/macro/pull/9524), merged 2026-11-04.

## Symptom

The provider settings page labeled Macro Connect grants as Powered by the hosted connector provider.

## Root cause

The connection model dropped the API's provider field, leaving `capabilityFacts` to label rows by mechanism alone.

## Fix

Keep the grant provider in `settings/connections/model.ts`. Use it with the existing flag in `capability-row.ts` and the retired connector adapter to show the appropriate connection label.

## How it was found

_not recorded_

## Prevention

`model.test.ts`, `capability-row.test.ts`, and the retired connector adapter cover provider mapping and labeling.

## Prior art

None found.
