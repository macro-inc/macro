---
pr: 5822
title: "fix(calendar): reachable events from AI tools, and copyable event links"
date: 2026-08-21
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/features/block-calendar/copy-event-mention.test.ts"
  - "apps/web/src/features/block-calendar/copy-event-mention.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-row.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-stacks.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/CalendarTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/ChatCompose.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/open-tool-event.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/open-tool-event.ts"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/src/inbound/toolset/mod.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): reachable events from AI tools, and copyable event links

[#5822](https://github.com/macro-inc/macro/pull/5822), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar events returned by the AI tools are now reachable: the event row on a create/update tool card opens the calendar, and the created-event toast gets an Open action. Copying an event produces a working link everywhere — the preview card and inbox rows wrote plain text (and rows wrote `/app/calendar_event/<id>`, which routes nowhere), so both now write the singleton calendar's deep link with the mention flavor behind it, matching what the calendar grid already did. `UpdateCalendarEvent` also gains `reminders` and `rsvp`, the last two things the calendar UI can change through the API that the tool could not.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/copy-event-mention.test.ts`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/open-tool-event.test.ts`

## Prior art

_not recorded_
