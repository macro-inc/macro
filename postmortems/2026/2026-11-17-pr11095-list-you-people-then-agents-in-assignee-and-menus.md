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
source: enriched
---

# fix(assignees): list you, people, then agents in assignee and @ menus

[#11095](https://github.com/macro-inc/macro/pull/11095), merged 2026-11-17.

## Symptom

Assignee menus could put agents ahead of the signed-in user and teammates. The channel mention menu could put unrelated agents ahead of exact name matches.

## Root cause

Pickers built agent-first rosters, and the mentions fuzzy search gave scattered-letter matches the same score as stronger name matches.

## Fix

`people-before-agents` orders rosters with the signed-in user first, then people and agents. Name ranking favors genuine word matches and requires agents to match the typed words.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editors/popover/EntityEditor.test.tsx` and `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts` cover ordering and search relevance.

## Prior art

None found.
