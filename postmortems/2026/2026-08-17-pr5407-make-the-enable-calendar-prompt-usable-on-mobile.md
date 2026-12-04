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
source: backfilled
---

# fix(calendar): make the enable-calendar prompt usable on mobile

[#5407](https://github.com/macro-inc/macro/pull/5407), merged 2026-08-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The mobile custom-toast layout stripped the body and close button, so the persistent "Enable calendar" prompt reduced to a bare title that couldn't be dismissed, with its action styled `text-panel` (a background token) and near-invisible. Persistent prompts now get the full card on mobile, queue one at a time instead of stacking, and no longer occupy the region's single replaceable slot — a passing transient toast used to tear one down and suppress it for the session.

Closing the calendar prompt persists across reloads, since nothing is broken while calendar is off and Settings > Email keeps a per-inbox "Enable calendar" button; reauth still re-asks every session.

https://github.com/user-attachments/assets/1ab98178-b840-4910-8eb0-808e97fb131e

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/GithubReauthenticationPrompt.test.tsx`
- `apps/web/src/lib/core/component/Toast/useKeyedPersistentToasts.test.ts`

## Prior art

_not recorded_
