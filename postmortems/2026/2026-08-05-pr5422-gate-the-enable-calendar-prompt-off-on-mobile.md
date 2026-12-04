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
source: enriched
---

# fix(calendar): gate the enable-calendar prompt off on mobile

[#5422](https://github.com/macro-inc/macro/pull/5422), merged 2026-08-05.

## Symptom

On phones, Enable Calendar could appear as an undismissable title bar over the composer.

## Root cause

The mobile custom toast layout removed the prompt body and close button, but `CalendarPermissionPrompt.tsx` still displayed it.

## Fix

`use-calendar-ui-flag.ts` adds `useCalendarPromptAllowed`, and `CalendarPermissionPrompt.tsx` uses it to gate the prompt. On phones it requires `enable-calendar-prompt-mobile`, which defaults off.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/use-calendar-ui-flag.test.ts` checks desktop and phone behavior with the flag off and on.

## Prior art

- [#5407](https://github.com/macro-inc/macro/pull/5407): Related change addressing the same mobile prompt layout.
