---
pr: 8873
title: "fix(calendar): keep event details beside the event when sections load late"
date: 2026-10-27
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/index.html"
  - "apps/web/src/features/calendar-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep event details beside the event when sections load late

[#8873](https://github.com/macro-inc/macro/pull/8873), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

The organizer of an event shared into a channel sees "Someone asked to join" at the top of the event details popover. That section loads after the popover opens, and it can make the popover jump on first open. Reproduced on dev with a 2560×1330 window, a gabtest1 event and a pending request from gabtest3. The popover opened below the event, aligned with its top. About 50 ms later the section arrived and the popover was too tall to fit below, so Kobalte's `flip` re-placed it above the event, bottom-aligned with the event's bottom. That moved it 395–447 px.

`flip` with no fallback list lets floating-ui try `right-end` and `left-end` whenever the popover overflows vertically. Every change in content height re-runs that choice. So any section that resolves after opening can move the popover from one edge of the event to the other.

## Fix

The popover now passes `flip="left-start"`. floating-ui then only tries `right-start` and `left-start`. Both share the same vertical overflow, so the side choice depends only on horizontal room, and the alignment never changes. When the popover doesn't fit below the event, `slide` moves it up until it does. This follows Google Calendar's event popover, which stays beside the event and shifts to fit instead of jumping above it.

```
before                          after
right-start ─ overflows ─┐      right-start ─ overflows ─┐
right-end   ◄────────────┘      left-start  (only if no horizontal room)
left-start / left-end           slide up by the overflow
```

Reserving the section's space while it loads was considered and rejected: nothing tells the client in advance whether an event has pending requests. Reserving space for every event the viewer can edit would shrink the popover on load in the common no-request case, which would cause the same flip in reverse.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/fixture.tsx`
- `apps/web/src/features/calendar-view/browser-test/index.html`
- `apps/web/src/features/calendar-view/browser-test/playwright.config.ts`
- `apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx`
- `apps/web/src/features/calendar-view/browser-test/vite.config.ts`

## Prior art

_not recorded_
