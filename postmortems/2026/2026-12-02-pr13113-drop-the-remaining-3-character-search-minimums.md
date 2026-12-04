---
pr: 13113
title: "fix(search): drop the remaining 3-character search minimums"
date: 2026-12-02
area: "search"
crates:
  - "search_service"
  - "suggestions"
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSearch.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useCalendarEventMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useCalendarEventMention.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "crates/search_service/src/api/search/crm_company.rs"
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/prompt/test.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(search): drop the remaining 3-character search minimums

[#13113](https://github.com/macro-inc/macro/pull/13113), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Search takes one- and two-character queries, but two places kept the old three-character floor:

- Calendar search and the calendar part of the @ mention menu each had their own `MIN_QUERY_LENGTH = 3` over the same search service. With two characters, calendar search shows "Type at least 3 characters to search events." and sends nothing, and the mention menu lists no events.
- The suggestions brief told its session that targeted searches need at least three characters.

## Fix

- `CalendarSearch.tsx` and `useCalendarEventMention.ts` gate on `validateSearchServiceText`, the check the rest of search uses, including the mention menu's other searches. Everything that keyed off the old floor now keys off it: the request, the current-results check, the loading state, the hint, and the results list.
- The calendar search hint now reads "Type part of an event's title." and shows only while the field is empty. Only the English changed; the periodic translation update carries the other languages.
- `crates/suggestions/src/domain/prompt.md` drops "at least 3 characters" from its search guidance. A test checks that every trigger's brief sets no minimum search length.
- The browser agent guide no longer gives calendar search or event mentions a three-character minimum. It also says the hint shows on the calendar search page; the header popover stays closed while its field is empty.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/CalendarSearch.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useCalendarEventMention.test.ts`

## Prior art

_not recorded_
