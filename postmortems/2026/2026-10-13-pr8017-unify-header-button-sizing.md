---
pr: 8017
title: "fix(calendar): unify header button sizing"
date: 2026-10-13
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): unify header button sizing

[#8017](https://github.com/macro-inc/macro/pull/8017), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The calendar header's **Booking link** button and its settings gear used the small control size: 24px tall, 12px text, 14px icons. Today, the period selector, search, and the period chevrons next to them are all 36px. This PR brings the booking-link controls up to the same geometry so the row reads as one set of controls. It comes from Valentina's feedback.

- **Booking link** (single link and multi-link dropdown) now uses `size="lg"` with `text-sm` and a 16px icon, matching Today and Month. Below `lg`, where the label hides, it's a 36×36 icon button with a 20px glyph (24px on phones), like the chevrons and search. The dropdown caret is 16px, matching Month's caret.
- **Booking link settings gear** now uses `icon-lg` with a 20px glyph (24px on phones).
- **Calendar settings gear** in the inline-preview header goes from `icon-md` to `icon-lg`, so it matches the booking-link gear that sits next to it.

The header's **New** menu keeps its sidebar-row height (32px) on purpose. It mirrors the sidebar's New button when the sidebar is collapsed.

[Calendar header before and after](https://cursor.com/agents/bc-04311a00-6e04-407a-9fcf-01b2b712a2a5/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcalendar-header-before-after.png)

## How it was found

_not recorded_

## Prevention

- Measured every header control's box, font size and icon size with Playwright against the local stack. I did this at 1440px, 900px and 560px desktop widths, plus emulated tablet and phone touch layouts, and compared the results with the original code.
- `bun type-check`, biome, and `just check` pass.
- I couldn't render the calendar inline-preview header locally. It only opens from calendar event rows, which need a connected Google calendar. The change there is a single `icon-md` to `icon-lg` swap.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-04311a00-6e04-407a-9fcf-01b2b712a2a5?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-04311a00-6e04-407a-9fcf-01b2b712a2a5&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
