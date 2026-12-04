---
pr: 10935
title: "fix(calendar): clear the tablet dock, drop dead touch preview header"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): clear the tablet dock, drop dead touch preview header

[#10935](https://github.com/macro-inc/macro/pull/10935), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Two follow-ups to the calendar's touch layouts:

- On a tablet, the floating dock sat over the calendar sidebar's footer and covered its Settings gear. Only a sliver about 4px wide could still be tapped.
- The calendar header's touch branch still had code for an inline preview. Touch devices never show Calendar as an inline preview, so that code never ran.

## Fix

- **Sidebar footer** (`CalendarSidebar.tsx`):
  - On touch, the footer adds `--mobile-content-inset-bottom` to its own 12px bottom padding. The bottom float host publishes that height (dock plus the floating New button), and these already pad by it: the email and Home lists, Soup lists, mobile search, the password vault, call details, and booking links. It uses the same calc-with-fallback form as the vault.
  - At 1180x820 the gear moves from 764-808px, under the dock, to 648-692px, clear of it.
  - Desktop has no touch, so its footer padding stays 12px. Phones show no sidebar.
- **Touch header** (`Header.tsx`):
  - Removes the New menu that rendered only for a touch preview.
  - Replaces `isMobile() && presentation === 'workspace'` (Availability) and `presentation === 'preview' || isMobile()` (Settings) with `isMobile()`. The two were already equivalent on every path that renders.
  - The desktop header and its inline-preview form are unchanged.
- **Test** (`Header.test.tsx`): the touch test now renders the touch header that actually appears (workspace). It checks that the header leaves creation to the bottom New action.
- **Docs** (`docs/agent-guide/calendar.md`):
  - Describes the footer's dock clearance.
  - Drops the text about a touch preview header, keeping the desktop fact that an inline preview uses its host's chrome.
  - Corrects the touch header's actions:
    - Phone: Availability, Booking links, Settings.
    - Tablet: period, previous/next, Search, Booking links. Settings is in the sidebar footer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/Header.test.tsx`

## Prior art

_not recorded_
