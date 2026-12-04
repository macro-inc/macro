---
pr: 559
title: "fix [properties-fe] - thread entity pills show email subject instead of id"
date: 2025-12-11
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/hooks/usePropertyEntityDisplay.tsx"
severity: user-facing
source: enriched
---

# fix [properties-fe] - thread entity pills show email subject instead of id

[#559](https://github.com/macro-inc/macro/pull/559), merged 2025-12-11.

## Symptom

Email-thread property pills displayed the thread ID where the subject belonged.

## Root cause

`usePropertyEntityDisplay` did not include `THREAD` in `PREVIEWABLE_ENTITY_TYPES` and returned the ID directly in its label switch.

## Fix

`js/app/packages/core/component/Properties/hooks/usePropertyEntityDisplay.tsx` now maps `THREAD` to the email preview type. Thread pills use the same preview-backed label branch as other supported entities, so the loaded subject can be shown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
