---
pr: 1523
title: "fix(calendar): find every open task the Add a task picker suggests when typing"
date: 2026-12-14
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/hooks/use-sidebar-task-search.ts"
  - "apps/web/src/features/calendar/core/sidebar-task-results.ts"
  - "apps/web/src/features/calendar/queries/sidebar-task-search.ts"
  - "apps/web/src/features/calendar-view/views/shared/sidebar-task-picker.tsx"
  - "postmortems/2026/2026-12-14-pr1523-find-every-open-task-the-add-a-task-picker-suggests.md"
severity: user-facing
source: written
---

# fix(calendar): find every open task the Add a task picker suggests when typing

[#1523](https://github.com/macro-inc/macro-internal/pull/1523).

## Symptom

The calendar's Add a task picker suggested a task such as "Testing ..." with
nothing typed, but typing "test" listed only other tasks: the suggestion
vanished as soon as its own name was typed.

## Root cause

`use-sidebar-task-search.ts` ran two unrelated lists. The suggestions were
Quick Access's recent open tasks of any assignee, dated or not. Typed text
switched to the search service alone, built from the Tasks view's My tasks tab
plus a "no due date" filter (`dueDate: { hasDate: false }`), and the same
filters were applied again to the results (`taskMatchesView`). Nothing was
matched locally. A suggestion assigned to someone else or with a due date
could therefore never be found by typing. The index itself prefix-matches
single words (`match_bool_prefix`), so "test" does reach "Testing".

## Fix

Typed text filters the suggestions at once with the composer Task tab's
matching (`matchesTokenSubsequences`) and keeps their order; the search
service's rows are appended once each below them, so its answer never moves
them. The search request (`sidebarTaskSearchRequest`) now covers what the
suggestions cover: open tasks (Backlog through In review) the viewer can see,
any assignee, dated or not, still a bounded name search of 20 a page. The
skeleton shows only while nothing is listed yet.

## How it was found

A report from dev with screenshots of the picker before and after typing.

## Prevention

Unit tests on the merge (a word prefix keeps a suggestion; search rows never
displace matching suggestions; stale search rows list only while they match)
and on the request (no assignee, owner or due-date filter; open statuses;
name search; 20 a page). Both fail against the old behaviour.

## Prior art

- #9144 (`postmortems/2026/2026-10-29-pr9144-search-projects-from-the-graphql-cache-instead-of.md`): rows vanished while typing when a typed picker swapped to a server-only source; filter the local list instead.
- #9029 (`postmortems/2026/2026-10-28-pr9029-keep-matching-channels-visible-and-prioritized.md`) and #8360 (`postmortems/2026/2026-10-20-pr8360-search-every-channel-the-user-is-in-from-the-rail.md`): merge local and server rows by id, local rows first.
- #1159 (`postmortems/2026/2026-12-12-pr1159-match-a-typed-word-only-as-an-unbroken-run-in-cmd-k-and-search.md`): entity pickers keep in-order letter matching while Cmd+K uses unbroken runs.
- #2778 (`postmortems/2026/2026-04-22-pr2778-prefix-match-text-fields-for-email-search.md`): an incomplete word found nothing until the query got a prefix clause.
