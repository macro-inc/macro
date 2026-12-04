---
pr: 10780
title: "fix(search): remove sidebar search fields that duplicate the header search"
date: 2026-11-14
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ViewSkeleton.tsx"
  - "apps/web/src/features/agents-view/agents-view-skeleton.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calls-view/components/calls-sidebar.tsx"
  - "apps/web/src/features/channels-view/channels-view-skeleton.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.ts"
  - "apps/web/src/features/passwords/components/vault-sidebar.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(search): remove sidebar search fields that duplicate the header search

[#10780](https://github.com/macro-inc/macro/pull/10780), merged 2026-11-14.

## Symptom

Some sidebar searches duplicated the view's list search and could change its query while an open detail concealed the results.

## Root cause

The sidebar header offered a search control even when its own list was not the search target.

## Fix

Remove duplicate sidebar search controls for views that already have list-header search. Keep sidebar search where the sidebar itself is searched.

## How it was found

A desktop layout audit checked which list each field controlled.

## Prevention

Updated `email-view/use-email-search-hotkeys.test.tsx`.

## Prior art

None found.
