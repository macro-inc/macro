---
pr: 11095
title: "fix(assignees): list you, people, then agents in assignee and @ menus"
date: 2026-11-17
area: "assignees"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.test.ts"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/hooks/useEntitiesForProperty.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
  - "apps/web/src/features/soup/assignee-picker.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
  - "apps/web/src/lib/core/user/people-before-agents.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(assignees): list you, people, then agents in assignee and @ menus

[#11095](https://github.com/macro-inc/macro/pull/11095), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Assignee menus listed every agent above the signed-in user and their teammates, and the @ menu in channel composers listed agents that don't match the query above people who do. Typing a teammate's first name could show two agents and a second person, none of them containing the name, above the teammate with that exact first name.

Two causes:

- The assignee roster was built agents first. The filter picker added agents, then you, then Unassigned, then team members; both property pickers passed `[...agents, ...team]`. The order came over from the earlier pickers, where agents were extra rows listed ahead of contacts; nothing chose it.
- The channel @ menu searched with `baseUserSearch`, which has no gap or start penalty, so any row holding the query's letters in order scored a fuzzy match of 1.0, the same as an exact name. `BOT_MENTION_BOOST` then multiplied bots' scores by 11. In the reported case the two agents scored about 6.1 and the best person at most about 1.4, and between people recency alone decided.

## Fix

One rule in `@core/user/people-before-agents`, shared by assignee menus and the @ menu's People rows:

```
unsearched:  you → other people (in the order the menu already had) → Macro → other agents and bots
searched:    people in search order; an agent is listed only if its name or handle holds
             every typed word, and goes after the last person whose name-match rank is
             as high or higher, so it leads only people it matches better
```

`@macro` still puts Macro above people who merely have "macro" in their email, and a person named Macro still comes first.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.test.ts`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts`

## Prior art

_not recorded_
