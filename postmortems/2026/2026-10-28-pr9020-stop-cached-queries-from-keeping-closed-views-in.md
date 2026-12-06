---
pr: 9020
title: "fix(web): stop cached queries from keeping closed views in memory"
date: 2026-10-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/queries/booking-sources.ts"
  - "apps/web/src/features/email-thread/queries/thread-operations.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useBookingLinkMention.ts"
  - "apps/web/src/lib/fullcalendar-solid/FullCalendar.tsx"
  - "apps/web/src/lib/queries/preview/preview.ts"
  - "apps/web/src/lib/queries/soup/graphql/optimistic-done.ts"
severity: user-facing
source: enriched
---

# fix(web): stop cached queries from keeping closed views in memory

[#9020](https://github.com/macro-inc/macro/pull/9020), merged 2026-10-28.

## Symptom

On iOS, opening and closing views could increase memory until the web content process was killed and the app reloaded.

## Root cause

Cached query callbacks retained component state after their views closed.

## Fix

Move query-option factories such as `bookingSettingsQueryOptions` to module scope and pass the needed values explicitly. Cached callbacks no longer capture the associated view.

## How it was found

A device reproduction and heap inspection showed detached elements and closed channel panes retained after garbage collection.

## Prevention

No new regression test added.

## Prior art

None found.
