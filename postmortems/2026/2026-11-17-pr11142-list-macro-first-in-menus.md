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
source: backfilled
---

# fix(mentions): list Macro first in @ menus

[#11142](https://github.com/macro-inc/macro/pull/11142), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

#11095 gave assignee menus and @ menus one order: you, people, then agents with Macro first among them. In @ menus that put Macro below every person, in channel composers (where it used to be first) as well as in Discussion inputs. Mentioning Macro is how people call the agent, so @ menus should list it first. Assignee menus keep #11095's order.

## Fix

The rule stays in one place, `@core/user/people-before-agents`. Its helpers take a `MenuOrder` with `viewerId` and an explicit `mention` option instead of a bare viewer id:

- `peopleBeforeAgents(rows, id, { viewerId, mention: true })` lists Macro, then you, then people, then the other agents and bots. Without `mention` the order is unchanged: you, people, then agents with Macro first.
- `placeAgentsAfterPeople` / `rankAgentsAfterPeople` (searching) put Macro at the top while its name starts with the query (`m`, `ma`, `mac`, `macro`), even above a person whose first name is the query. When the query only appears inside the name (`cro`), Macro is placed like any other agent, after the people who match as well. Other agents keep #11095's rule: never above a person who matches as well, and agents that match only by scattered letters are dropped.
- `useUsersMention` passes `mention: true` in both modes, scoped (channel participants plus the built-in agents) and directory (Discussion inputs). Phones pin the hook's first rows above the blended list, so Macro is also the first pinned row there.

Both Macro bot ids count as Macro; the mention menu only ever shows one of them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`
- `apps/web/src/lib/core/user/people-before-agents.test.ts`

## Prior art

_not recorded_
