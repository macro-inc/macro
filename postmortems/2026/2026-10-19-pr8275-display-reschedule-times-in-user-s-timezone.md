---
pr: 8275
title: "fix(scheduling): display reschedule times in user's timezone"
date: 2026-10-19
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
severity: user-facing
source: backfilled
---

# fix(scheduling): display reschedule times in user's timezone

[#8275](https://github.com/macro-inc/macro/pull/8275), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

When users go to reschedule a booked call, the available times were shown in the host's timezone (the schedule's timezone), not the user's own timezone. This led to users accidentally booking the wrong time - as reported by Jude, who booked a call "super late" with Jacob by mistake.

The initial booking flow already handles this correctly by defaulting to the user's browser timezone and providing a timezone selector, but the reschedule flow was using the host's timezone instead.

## Fix

- Added a timezone selector to the reschedule form, matching the initial booking flow
- Default to the user's browser timezone using `Intl.DateTimeFormat().resolvedOptions().timeZone`
- Display available time slots in the user's selected timezone
- Removed the fixed hint text that showed the host's timezone
- Simplified the component by removing the now-unused `timeZone` prop

## How it was found

_not recorded_

## Prevention

Code verified via browser DevTools showing the timezone implementation:

[Code verification showing TimeZoneInput import and usage](https://cursor.com/agents/bc-ba7aaac2-57f5-45d5-b65a-9182387956f5/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fscreenshots%2Freschedule-form-code-verification.webp)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-ba7aaac2-57f5-45d5-b65a-9182387956f5?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ba7aaac2-57f5-45d5-b65a-9182387956f5&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
