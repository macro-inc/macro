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
source: backfilled
---

# fix(mentions): ask search again whenever the @ menu shows it

[#8753](https://github.com/macro-inc/macro/pull/8753), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

The composer's @ menu searches calendar events (your own and those shared with your channels) and, without Quick Access, emails through the search service. Those answers sat in the client cache for the default 5 minutes, so the same search replayed an earlier answer. After an event was made private, its sharee kept seeing it in the @ menu until a reload, and picking it only produced a No Access chip. The search service already filters by current access on every request, so this was purely client caching.

## Fix

Nothing tells a viewer that they lost access. A calendar event made private, a channel share revoked, removal from a channel: every realtime path picks its recipients after the change, so the person who lost access is never among them. The precedents follow from that:

- The GraphQL Soup live query uses `cache-and-network`: it shows what it has and refetches on every mount. The @ menu's searches now do the same through a new `staleTime` option on `useSearchSoupQuery`, set to 0 for the event and email mention searches. Reopening the menu or coming back to a term shows the earlier answer at once and replaces it when the new one lands, so a row the viewer can no longer see drops out within a request.
  REST Soup lists already behave this way in practice: `soupItemsQueryOptions` passes an unset `staleTime` through, which replaces the client's 5-minute default with 0.
- `refreshSharedAccess`, the client's one access-change handler (run on `access_requests_changed`, access-granted and access-requested notifications, and the viewer's own sharing changes), already refreshes every Soup list. It now also drops cached search answers, so mounted searches anywhere refetch and the rest refetch when next shown.

An unset `staleTime` is left out of the search options entirely, for that same reason: passing `undefined` would replace the client's 5-minute default rather than inherit it, and every other search consumer would start refetching on mount.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/access-requests/requests.test.ts`
- `apps/web/src/lib/queries/soup/search.test.tsx`

## Prior art

_not recorded_
