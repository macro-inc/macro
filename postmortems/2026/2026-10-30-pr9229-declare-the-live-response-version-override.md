---
pr: 9229
title: "fix(opensearch): declare the live response-version override"
date: 2026-10-30
area: "opensearch"
crates: []
paths:
  - "infra/stacks/opensearch/index.ts"
severity: internal
source: backfilled
---

# fix(opensearch): declare the live response-version override

[#9229](https://github.com/macro-inc/macro/pull/9229), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Both OpenSearch domains already have `override_main_response_version` set, which is why the root endpoint reports 7.10.2, but the stack never declared it, so every prod release planned an `advancedOptions` update that AWS ignored. Declaring the live value removes that diff: `pulumi preview` now shows 9 unchanged on both prod and dev, so merging changes nothing on either domain.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
