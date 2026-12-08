---
pr: 14740
title: "fix(agents): leave deleted conversations in their split"
date: 2026-12-08
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/app/block-toolbar.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/file-delete-request.ts"
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/leave-deleted-agent-session.ts"
  - "apps/web/src/features/block-agent/views/agent-session-header.tsx"
  - "apps/web/src/features/block-agent/views/mobile/agent-session-header.tsx"
  - "apps/web/src/features/block-agent/views/mobile/redesigned-session-header/redesigned-session-header.tsx"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "docs/agent-guide/ai-chat.md"
  - "postmortems/2026/2026-12-08-pr14740-leave-deleted-conversations-in-their-split.md"
severity: user-facing
source: written
---

# fix(agents): leave deleted conversations in their split

[#14740](https://github.com/macro-inc/macro/pull/14740).

## Symptom

Deleting a conversation opened beside Agents left its transcript and split on screen even after the server no longer returned the session.

## Root cause

The workspace deletion callback requested its composer instead of leaving the deleted route through split history. Agents could already belong to the neighboring pane, so replacement did not move the deleted conversation's pane. Standalone headers used the generic recent-list fallback without the conversation's shared deletion-history handling.

## Fix

Use `leaveDeletedEntry` with the session's route claim and owning pane for workspace and standalone headers. Capture the deleted entity ID when its menu action starts, including session IDs adopted after creation fallback, and carry that ID through completion. It returns to surviving history, closes a fresh split beside others, or opens Agents in a lone pane, then removes every alias of the conversation from history.

## How it was found

Reproduced in the running development app using a throwaway conversation, Shift-click, and title-menu deletion. A read-only request confirmed deletion while the transcript remained visible.

## Prevention

Real split-router regression tests cover sibling closure, surviving conversation history, route aliases, direct-link fallback, standalone phone navigation, and deletion finishing during a newer navigation. Three fail with the previous composer-replacement behavior. Resolved-ID tests cover an adopted route and a deletion completing after a newer conversation opens.

## Prior art

- [#14567](https://github.com/macro-inc/macro/pull/14567): Shared deletion helper established split closure and history cleanup; conversations were excluded.
- [#14703](https://github.com/macro-inc/macro/pull/14703): Leave a deleted item before pruning its sole history entry.
- [#14726](https://github.com/macro-inc/macro/pull/14726): Include standalone phone routes in deletion handling.
- [#14021](https://github.com/macro-inc/macro/pull/14021): A composer fallback may be ignored when its location is already shown.
- [#13368](https://github.com/macro-inc/macro/pull/13368): Conversation selection follows the route that Back restores.
