---
pr: 9058
title: "fix(calendar): keep the guest editors whole when the event sits low"
date: 2026-10-28
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the guest editors whole when the event sits low

[#9058](https://github.com/macro-inc/macro/pull/9058), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

With an event low in the window, pressing Forward invitation in its details opened the editor below the button with about 140 px of room. The picker and its suggestions kept their height, so the people already picked and the Invited list got about 12 px and you couldn't see who you were forwarding to before pressing Forward. Add guests uses the same popover (`GuestEditorAction` in `EventGuests.tsx`) and squeezes the same way.

The cause is a feedback loop between the popover's height and Kobalte's placement. The editor's `max-height` is `--kb-popper-content-available-height`, which floating-ui's `size` middleware sets to the room on the side the popover sits on. `flip` only moves the popover when it overflows, and once its height is capped to the room below, it never overflows again. So if the editor is first placed while it is short (in the harness, before the picker's contacts arrive) it stays below the button for good and its content shrinks into whatever room there is.

## Fix

The editor now passes `flip="top-end" slide overlap`, following the event details popover (#8873): it flips only to the other side of its button, keeping its right-edge alignment, and slides when neither side fits.

`overlap` enables floating-ui's shift on the vertical axis. With that axis shiftable, `size` reports the whole window's height instead of the room below the button, so the editor keeps its natural height (capped at 30rem as before). `flip` then sees the overflow and moves the editor above its button, and when neither side has room `overlap` slides it over the button so the whole editor stays in the window.

```
before                                   after
bottom-end, max-height = room below      bottom-end, max-height = window
content grows → clamped, never flips     content grows → overflows → top-end
picked people squeezed to ~0 px          neither side fits → slides over its button
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx`
- `apps/web/src/features/calendar-view/browser-test/vite.config.ts`

## Prior art

_not recorded_
