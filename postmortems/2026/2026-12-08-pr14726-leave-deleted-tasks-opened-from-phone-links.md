---
pr: 14726
title: "fix(tasks): leave deleted tasks opened from phone links"
date: 2026-12-08
area: "tasks"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/features/tasks-view/leave-deleted-tasks.ts"
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(tasks): leave deleted tasks opened from phone links

[#14726](https://github.com/macro-inc/macro/pull/14726).

## Symptom

On a phone, deleting a task opened through a Tasks or time-view link left the deleted task visible. Back could loop through the same task, and deleting its row from another split left its pane open.

## Root cause

The Tasks fallback appended its standalone task redirect instead of replacing the original detail entry. That earlier entry looked like a Tasks list to the standalone header's return-to-list selector, so Delete returned to the same task through another redirect. Row deletion recognized hosted task route leaves but skipped the standalone `legacy-content` task leaf.

## Fix

The Tasks fallback alone now passes `mergeHistory` to its redirect. Task deletion also recognizes standalone task leaves: it returns to surviving history, closes a fresh pane beside other splits, or replaces a lone fresh pane with Home. Document leaves keep their existing handler.

## How it was found

Touch browser reproduction, split-history inspection, and a debugger trace of the standalone header callback. An isolated one-line experiment fixed Back and header Delete but reproduced the remaining other-split row deletion failure.

## Prevention

Real-router regression cases fail without standalone-task cleanup and cover the sibling-pane, Home fallback, and preceding-list outcomes, including browser history. A document control preserves the scope. Browser verification covers the Tasks-only redirect replacement and touch title-menu behavior.

## Prior art

- [#14641](https://github.com/macro-inc/macro/pull/14641): phone deletion must replace its page before removing aliases; its test supplied a list destination without exercising the redirect alias.
- [#14589](https://github.com/macro-inc/macro/pull/14589): a component Tasks entry can represent a task detail, so workspace identity alone is insufficient.
- [#14654](https://github.com/macro-inc/macro/pull/14654): My week and Team share the time-task leaf.
- [#14567](https://github.com/macro-inc/macro/pull/14567): leave the visible deleted item before removing its history entries.
- [#4426](https://github.com/macro-inc/macro/pull/4426): redirect replacement intent must reach browser history.
