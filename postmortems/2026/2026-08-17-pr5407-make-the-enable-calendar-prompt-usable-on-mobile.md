---
pr: 5407
title: "fix(calendar): make the enable-calendar prompt usable on mobile"
date: 2026-08-17
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/auth/GithubReauthenticationPrompt.test.tsx"
  - "apps/web/src/features/auth/GithubReauthenticationPrompt.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/useKeyedPersistentToasts.test.ts"
  - "apps/web/src/lib/core/component/Toast/useKeyedPersistentToasts.ts"
severity: user-facing
source: enriched
---

# fix(calendar): make the enable-calendar prompt usable on mobile

[#5407](https://github.com/macro-inc/macro/pull/5407), merged 2026-08-17.

## Symptom

On mobile, the Enable Calendar prompt lost its body and close button, and its action was hard to see. A transient toast could also remove it.

## Root cause

The mobile custom-toast layout omitted those controls, and the persistent prompt shared a replaceable toast slot.

## Fix

Give persistent prompts the full mobile card and queue them separately in `ToastRegion.tsx`. Persist dismissal in `apps/web/src/features/auth/CalendarPermissionPrompt.tsx` so the calendar prompt stays closed after reload.

## How it was found

_not recorded_

## Prevention

Add keyed persistent toast coverage in `apps/web/src/lib/core/component/Toast/useKeyedPersistentToasts.test.ts` and update the reauthentication prompt test.

## Prior art

None found.
