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
source: backfilled
---

# fix(web): stop cached queries from keeping closed views in memory

[#9020](https://github.com/macro-inc/macro/pull/9020), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

On iOS, the native app sometimes reloads from scratch. Each reload is iOS killing WebKit's WebContent process for going over its memory limit (`ActiveSoft 1536 MB` on an iPhone 12 mini). In the last 7 days, the most-affected user had 42 kills, 24 of them within 10 minutes of the previous restart. In more than half of their kills, and of the next-most-affected user's, a channel was open.

On an iPhone 12 mini with a production account, opening the same 13 Home items twice grew WebContent from 699 MB to 1264 MB. After a forced GC, 7 closed channel panes and 14,309 detached elements were still in memory.

Heap snapshots traced most of those panes to TanStack Query. A cached query keeps its last observer's options. So a `queryFn`, `select` or `initialData` created inside a hook keeps that hook's scope alive after the view closes, and through the scope's query proxies and Solid owner it keeps the pane's DOM too. That lasts until the query is collected: 10 minutes by default, and never for the session-long queries.

```
Query ─ options.select (inline) ─ hook scope ─ query proxy ─ Solid owner ─ closed pane + DOM
Query ─ options.select (module function)                                    (pane collectable)
```

## Fix

Each holder's cached callbacks move to module-scope option factories that take plain IDs and flags, as the "Query callback lifetimes" section of `.agents/rules/web/data.md` already asks. The calendar fix is separate: an unowned-memo leak in the FullCalendar wrapper.

With all five fixes, the same device and account retained 3 closed panes after about 24 opens, down from 7. Memory grew about 290–390 MB, down from 565 MB. The Home items differ between runs, so the MB figures vary by roughly ±100 MB, and the pane count is the more reliable measure.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
