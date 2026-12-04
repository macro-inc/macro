---
pr: 5880
title: "fix(email): preserve the split layout across Gmail consent"
date: 2026-08-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/constants/routerBase.ts"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/return-layout.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
severity: user-facing
source: enriched
---

# fix(email): preserve the split layout across Gmail consent

[#5880](https://github.com/macro-inc/macro/pull/5880), merged 2026-08-24.

## Symptom

Completing email consent discarded the open splits and sent users to a mail and settings layout.

## Root cause

Consent replaced the page, and `features/auth/EmailAuth.tsx` had no saved layout URL to reconstruct the previous splits.

## Fix

Store the layout URL and Settings return route in session storage keyed by the new link ID. Restore them in the callback, or open the default layout with Connections docked when there is no saved state.

## How it was found

_not recorded_

## Prevention

Add return-layout coverage in `lib/core/email-link/return-layout.test.ts`.

## Prior art

- [#5167](https://github.com/macro-inc/macro/pull/5167): Earlier fix to preserve URL parameters when opening and closing Settings.
