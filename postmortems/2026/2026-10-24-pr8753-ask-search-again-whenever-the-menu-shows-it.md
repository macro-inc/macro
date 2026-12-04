---
pr: 8753
title: "fix(mentions): ask search again whenever the @ menu shows it"
date: 2026-10-24
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useCalendarEventMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEmailSearchMention.ts"
  - "apps/web/src/lib/queries/access-requests/requests.test.ts"
  - "apps/web/src/lib/queries/access-requests/requests.ts"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
severity: user-facing
source: enriched
---

# fix(mentions): ask search again whenever the @ menu shows it

[#8753](https://github.com/macro-inc/macro/pull/8753), merged 2026-10-24.

## Symptom

The mention menu could keep showing a calendar event after access was lost, and choosing it produced a No Access chip.

## Root cause

The event and email mention queries reused the default search cache freshness window, and access refresh did not invalidate cached search results.

## Fix

Use a zero stale time for calendar and email mention searches so they refresh when shown. Have `refreshSharedAccess` also invalidate the Soup search namespace.

## How it was found

_not recorded_

## Prevention

Cover search freshness and access invalidation in `lib/queries/soup/search.test.tsx` and `lib/queries/access-requests/requests.test.ts`.

## Prior art

None found.
