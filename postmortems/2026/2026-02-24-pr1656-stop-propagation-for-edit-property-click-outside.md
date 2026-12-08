---
pr: 1656
title: "fix(properties): stop propagation for edit property click-outside"
date: 2026-02-24
area: "properties"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/EditPropertyValueModal.tsx"
severity: user-facing
source: enriched
---

# fix(properties): stop propagation for edit property click-outside

[#1656](https://github.com/macro-inc/macro/pull/1656), merged 2026-02-24.

## Symptom

Clicking outside the property editor could also trigger an ancestor click handler.

## Root cause

The overlay in `EditPropertyValueModal` called `handleClose` without stopping propagation.

## Fix

`EditPropertyValueModal.tsx` stops propagation on the overlay click and then calls `handleClose`. The same click dismisses the editor without bubbling to surrounding handlers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
