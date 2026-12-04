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
source: enriched
---

# fix(search): drop the remaining 3-character search minimums

[#13113](https://github.com/macro-inc/macro/pull/13113), merged 2026-12-02.

## Symptom

Calendar search and calendar mentions sent no request for one- or two-character queries, and the suggestions agent was told to avoid them.

## Root cause

`CalendarSearch.tsx` and `useCalendarEventMention.ts` each retained a local three-character minimum. The suggestions prompt encoded the same limit.

## Fix

The two UI paths use the shared search-text validator and update their state and hints to match. `suggestions/src/domain/prompt.md` drops the obsolete minimum.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/CalendarSearch.test.tsx`, `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useCalendarEventMention.test.ts`, and `crates/suggestions/src/domain/prompt/test.rs` cover the changed validation and guidance.

## Prior art

None found.
