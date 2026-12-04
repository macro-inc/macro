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
source: backfilled
---

# fix(search): remove sidebar search fields that duplicate the header search

[#10780](https://github.com/macro-inc/macro/pull/10780), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

Most desktop views had a search icon in the sidebar header that opened a second search field. Where the view also has a search field in its list header, the sidebar one held the same query, and with a detail in the list's place it changed nothing on screen: in Email with a thread open, typing there left the thread up and showed no results.

## Fix

The rule: a sidebar search field stays only where the sidebar is itself the list being searched. Audited on dev at 1440px and 760px:

| View | What the sidebar field did | Header field | Decision | Why |
| --- | --- | --- | --- | --- |
| Email | Same query as the header; no visible effect with a thread or new email open | Yes | Remove | Duplicate, and dead with a thread open |
| Drive | Same query as the header; with a folder open the list failed to load | Yes (hidden inside a folder on purpose) | Remove | Duplicate; inside a folder it only produced an error |
| Calls | Same query as the header | Yes | Remove | Duplicate |
| Reviews | Same query as the header | Yes | Remove (desktop) | Duplicate; the touch sidebar field is a different control and stays |
| Passwords | Same query as the header | Yes | Remove | Duplicate |
| Customers | Same company or people query as the header | Yes | Remove | Duplicate |
| Tasks, Projects | Same query as the header | Yes | Remove | Duplicate |
| Calendar | Same event search as the header | Yes | Remove | Duplicate |
| Home | Searches the Home list, which is the sidebar | No | Keep | The only search for that list |
| Chat | Searches the conversation list in the sidebar | No | Keep | The sidebar is the list |
| Agents | Searches the conversation list in the sidebar | No | Keep | The sidebar is the list |

In every view that lost its sidebar field the header field is still present at 760px. Touch layouts never rendered the sidebar field, so phones are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx`

## Prior art

_not recorded_
