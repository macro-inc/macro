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
source: enriched
---

# fix(calendar): reachable events from AI tools, and copyable event links

[#5822](https://github.com/macro-inc/macro/pull/5822), merged 2026-08-21.

## Symptom

Calendar events produced by AI tools were hard to open, and copied event links from the
inbox or preview could fail to navigate.

## Root cause

Event rows and toasts lacked open actions. The inbox used the generic single-entity
route for a calendar event, even though calendar navigation targets the singleton
calendar.

## Fix

`apps/web/src/features/block-calendar/copy-event-mention.ts` builds the calendar deep
link and clipboard mention. The inbox and preview use that path, and the AI tool cards
and creation toast open the event in the calendar. The update tool also accepts
reminders and RSVP.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-calendar/copy-event-mention.test.ts` covers copying events,
the calendar `open-tool-event.test.ts` covers tool navigation, and
`crates/calendar_events/src/inbound/toolset/test.rs` adds update-tool coverage.

## Prior art

- [#5728](https://github.com/macro-inc/macro/pull/5728): Also corrects how tool updates target calendar event occurrences.
