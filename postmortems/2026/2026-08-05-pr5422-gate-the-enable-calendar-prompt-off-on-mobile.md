---
pr: 5422
title: "fix(calendar): gate the enable-calendar prompt off on mobile"
date: 2026-08-05
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar/use-calendar-ui-flag.test.ts"
  - "apps/web/src/features/calendar/use-calendar-ui-flag.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): gate the enable-calendar prompt off on mobile

[#5422](https://github.com/macro-inc/macro/pull/5422), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hides the "Enable calendar" prompt on phones behind a new `enable-calendar-prompt-mobile` flag, off by default everywhere including dev. The mobile custom-toast layout drops the body and close button, so the prompt lands as a bare title over the composer with no way to dismiss it.

Desktop is unchanged, and Settings > Email keeps a per-inbox "Enable calendar" button, so the action stays reachable while the prompt is off. Turn the flag on in PostHog once the mobile layout is fixed — #5407 is the alternative that fixes the layout instead.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/use-calendar-ui-flag.test.ts`

## Prior art

_not recorded_
