---
pr: 8679
title: "fix(settings): keep the Settings sheet open when Connect email is cancelled"
date: 2026-10-23
area: "settings"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/settings/Email.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): keep the Settings sheet open when Connect email is cancelled

[#8679](https://github.com/macro-inc/macro/pull/8679), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On a phone, Settings is a sheet. Settings → Email → Add account opened the Connect email sheet on top of it, and pressing Cancel there (or Escape, which is also Android Back) closed the Settings sheet too, so the user lost their place in Settings. Main behaved this way both before and after #8670.

The Connect email sheet was the app-root `AddInboxDialog` from `Layout`. corvu's dismiss handling (solid-dismissible) keeps one layer stack per Solid context. A dialog mounted outside the Settings sheet's component tree starts its own stack, so the Settings sheet still saw itself as the top layer: Cancel's pointerup landed outside its content and dismissed it, and both stacks answered Escape.

## Fix

Every other entry point to "add an inbox" (the Email empty state, the inbox selector, mobile onboarding) calls `useAddInboxFlow()`. With no provider given, it opens the provider choice through `openDialog(..., { owner })` under the calling component's owner. That precedent is followed here: Email settings already holds `startAddInbox = useAddInboxFlow()` for reconnecting and enabling calendars, so its Connect email and Add account actions now call it too. The provider sheet then nests in the Settings sheet's dismiss stack: Cancel, Escape and a tap on the dimmed Settings sheet close only Connect email and leave Settings → Email in place.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
