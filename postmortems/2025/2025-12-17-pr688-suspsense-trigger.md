---
pr: 688
title: "fix(ai): suspsense trigger"
date: 2025-12-17
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/signal/tabAttachments.ts"
severity: user-facing
source: enriched
---

# fix(ai): suspsense trigger

[#688](https://github.com/macro-inc/macro/pull/688), merged 2025-12-17.

## Symptom

Resolving email tab attachments could trigger a Suspense boundary.

## Root cause

`useTabAttachments` in `tabAttachments.ts` read `emailQuery.data` whenever the query was neither loading nor in error, without requiring an explicit success state.

## Fix

`useTabAttachments` now reads `emailQuery.data` only when `emailQuery.isSuccess` is true. The email lookup uses an empty array in other states.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#624](https://github.com/macro-inc/macro/pull/624): Fixed earlier automatic chat attachment behavior in the same hook.
