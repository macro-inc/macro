---
pr: 4118
title: "fix(email): show inboxes when multi-inbox flag is off, open Email settings tab after add"
date: 2026-06-16
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/settings/Email.tsx"
severity: user-facing
source: enriched
---

# fix(email): show inboxes when multi-inbox flag is off, open Email settings tab after add

[#4118](https://github.com/macro-inc/macro/pull/4118), merged 2026-06-16.

## Symptom

Turning off multi-inbox hid already-linked secondary inboxes from Email settings. Completing an inbox link opened Account settings.

## Root cause

In `settings/Email.tsx`, the section was gated only on the feature flag. `EmailAuth.tsx` selected the Account tab after authentication.

## Fix

Email settings render the existing inbox list when secondary inboxes are present and gate the Add action separately. `EmailAuth.tsx` now opens the Email tab.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
