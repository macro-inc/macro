---
pr: 11142
title: "fix(mentions): list Macro first in @ menus"
date: 2026-11-17
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/soup/assignee-picker.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
  - "apps/web/src/lib/core/user/people-before-agents.test.ts"
  - "apps/web/src/lib/core/user/people-before-agents.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mentions): list Macro first in @ menus

[#11142](https://github.com/macro-inc/macro/pull/11142), merged 2026-11-17.

## Symptom

The built-in assistant appeared below people in channel and Discussion mention menus.

## Root cause

The shared people-before-agents ordering was applied identically to assignee and mention menus.

## Fix

Add a mention-specific order to `people-before-agents` and pass it from `useUsersMention`. Put the built-in assistant first for blank queries and matching prefixes, while retaining the existing order in assignee menus.

## How it was found

_not recorded_

## Prevention

Update `people-before-agents.test.ts` and `useUsersMention.test.ts` for the two menu policies.

## Prior art

- [#11095](https://github.com/macro-inc/macro/pull/11095): Introduced the shared assignee and mention ordering that moved the assistant down.
