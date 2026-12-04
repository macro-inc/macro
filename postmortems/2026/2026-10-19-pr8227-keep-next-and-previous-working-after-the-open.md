---
pr: 8227
title: "fix(email): keep next and previous working after the open thread leaves"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/use-list-detail-navigation.ts"
  - "apps/web/src/features/block-email/use-email-list-navigation.test.ts"
  - "apps/web/src/features/block-email/use-email-list-navigation.ts"
  - "apps/web/src/features/email-thread/core/adjacent-email.test.ts"
  - "apps/web/src/features/email-thread/core/adjacent-email.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(email): keep next and previous working after the open thread leaves

[#8227](https://github.com/macro-inc/macro/pull/8227), merged 2026-10-19.

## Symptom

After replying from Signal or Noise, the open thread could disappear from the list and disable previous and next navigation. A draft could also move the thread to the top and change which threads were skipped.

## Root cause

Detail navigation computed neighbors from the open thread's current position and had no general fallback when that row moved or disappeared.

## Fix

`use-list-detail-navigation.ts` saves the open entity's position and neighbors for subsequent navigation. `adjacent-email.ts` and the email hosts use that anchor when a thread moves or disappears.

## How it was found

_not recorded_

## Prevention

`use-email-list-navigation.test.ts`, `adjacent-email.test.ts`, and `use-email-detail-list-navigation.test.ts` cover email navigation after list changes.

## Prior art

None found.
