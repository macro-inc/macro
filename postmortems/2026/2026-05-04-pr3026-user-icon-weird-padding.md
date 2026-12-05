---
pr: 3026
title: "fix(soup): user icon weird padding"
date: 2026-05-04
area: "soup"
crates: []
paths:
  - "js/app/packages/core/component/UserIcon.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-sender-icon.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
severity: user-facing
source: enriched
---

# fix(soup): user icon weird padding

[#3026](https://github.com/macro-inc/macro/pull/3026), merged 2026-05-04.

## Symptom

User icons in soup had incorrect padding.

## Root cause

`UserIcon.tsx` hardcoded `inline-flex` and `leading-none` in the root styling.

## Fix

Remove the two classes from `UserIcon`. Name the sender-presence check in `notification-sender-icon.tsx` and clean up the notification stack wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
