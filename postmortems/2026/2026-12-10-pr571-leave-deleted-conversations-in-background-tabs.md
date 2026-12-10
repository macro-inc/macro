---
pr: 571
title: "fix(agents): leave deleted conversations in background tabs"
date: 2026-12-10
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/features/block-agent/leave-deleted-agent-session.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-10-pr571-leave-deleted-conversations-in-background-tabs.md"
severity: user-facing
source: written
---

# fix(agents): leave deleted conversations in background tabs

[#571](https://github.com/macro-inc/macro-internal/pull/571).

## Symptom

When an agent conversation is open in a background desktop tab and deleted from another tab, switching back to the background tab still shows the deleted conversation instead of returning to its preceding page or Agents.

## Root cause

`leaveDeletedAgentSession` only passed the active `pane` to `leaveDeletedEntry`. Although `leaveDeletedEntry` already pruned the deleted conversation from every retained pane's history, removing history alone cannot clear a parked pane's sole current entry without also passing each parked pane showing the conversation and permitting a duplicate Agents destination.

## Fix

In `leaveDeletedAgentSession`, collect any parked pane from `router.retainedPanes()` that currently shows the deleted conversation alongside the active pane, and pass all matching pages to `leaveDeletedEntry`. Its Agents fallback navigates with `allowDuplicate: !router.panes().includes(target)` so a parked tab can land on Agents even when Agents is already open in the active tab, matching `leaveDeletedProject` and `leaveDeletedTasks`.

## How it was found

Identified during code review following background-tab deletion cleanup for projects, documents, and tasks, and reproduced in a local development build with the desktop-tab gates enabled.

## Prevention

Real-router unit tests in `leave-deleted-entry.test.ts` cover parked conversation history pruning, sole parked `/agents`, `/coders`, and `/agent` panes falling back to Agents when Agents is active elsewhere, leaving both an active pane and a parked pane showing the deleted conversation, and returning a parked conversation to the surviving conversation before it. The parked-pane current-page tests fail before the fix and pass after.

## Prior art

- [#14740](https://github.com/macro-inc/macro/pull/14740): Added `leaveDeletedAgentSession` using `leaveDeletedEntry` for the active split.
- [#14754](https://github.com/macro-inc/macro/pull/14754): Extended `leaveDeletedEntry` for multiple pages and updated projects, documents, and tasks to leave deleted items in background tabs.
- [#14567](https://github.com/macro-inc/macro/pull/14567): Introduced the shared `leaveDeletedEntry` split-close and history-cleanup helper.
- [#14703](https://github.com/macro-inc/macro/pull/14703): Leave deleted current entries before pruning their sole history entry.
- [#11377](https://github.com/macro-inc/macro/pull/11377): Distinguished parked retained panes from open panes during tab cleanup.
