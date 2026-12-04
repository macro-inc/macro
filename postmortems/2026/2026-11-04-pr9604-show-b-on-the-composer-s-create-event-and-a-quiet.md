---
pr: 9604
title: "fix(email): show b on the composer's Create event and a quiet loading spinner"
date: 2026-11-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/MobileEventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-parts.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-state.ts"
  - "apps/web/src/features/email-compose/context/compose-hotkey-scope.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): show b on the composer's Create event and a quiet loading spinner

[#9604](https://github.com/macro-inc/macro/pull/9604), merged 2026-11-04.

## Symptom

The standalone email composer showed no shortcut for Create event. During event extraction, loading text shifted the form down.

## Root cause

The `b` binding lived only in the thread scope, and `EventComposerSplit.tsx` rendered status above the form fields.

## Fix

The standalone toolbar registers the shortcut in `ComposeHotkeyScope`. The event forms render an accessible spinner beside their actions through the shared status slot.

## How it was found

Both behaviors were seen in development after the earlier email-to-event change.

## Prevention

`apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx` updates event composer status coverage.

## Prior art

- [#9534](https://github.com/macro-inc/macro/pull/9534): introduced the event composer flow adjusted here.
