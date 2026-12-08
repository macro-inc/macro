---
pr: 8880
title: "fix(calls): allow native Android call pushes to publish to FCM"
date: 2026-10-27
area: "calls"
crates: []
paths:
  - "docs/development/android.md"
  - "infra/packages/shared/src/macro_notify.ts"
  - "infra/stacks/cloud-storage-service/index.ts"
severity: internal
source: enriched
---

# fix(calls): allow native Android call pushes to publish to FCM

[#8880](https://github.com/macro-inc/macro/pull/8880), merged 2026-10-27.

## Symptom

Native Android calls did not ring because their push failed before reaching device delivery.

## Root cause

The document storage task's SNS policy included the iOS VoIP platform only and omitted the Android platform ARN.

## Fix

Export the Android push platform ARN through `macro_notify.ts` and authorize publish from the storage service role. The Android call push can reach the delivery platform.

## How it was found

All 11 observed Android push spans over two weeks showed SNS authorization failures.

## Prevention

No new regression test added.

## Prior art

- [#7294](https://github.com/macro-inc/macro/pull/7294): Moved native call push publication to the document storage service.
