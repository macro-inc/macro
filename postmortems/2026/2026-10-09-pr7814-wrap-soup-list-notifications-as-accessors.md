---
pr: 7814
title: "fix(dynamic-ui): wrap soup list notifications as accessors"
date: 2026-10-09
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.test.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/entity/tests/filter.test.ts"
  - "apps/web/src/features/entity/utils/filter.test.ts"
  - "apps/web/src/features/entity/utils/filter.ts"
severity: user-facing
source: backfilled
---

# fix(dynamic-ui): wrap soup list notifications as accessors

[#7814](https://github.com/macro-inc/macro/pull/7814), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Wrap agent-list rows with `withEntityNotifications`, same as the other soup lists.
- Read notification arrays or accessors in `unreadFilterFn`, without touching notifications on mailbox-unread emails (Home unread scan).

## How it was found

_not recorded_

## Prevention

Array unread for documents and email reminders; unread emails still skip the accessor; list widget wrap produces a function.

`just check` and `bun run type-check` passed locally, plus the home-unread and filter suites.


<div><a href="https://cursor.com/agents/bc-5a7566e8-b14a-49b4-8206-4f11a5eeedca?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5a7566e8-b14a-49b4-8206-4f11a5eeedca&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
