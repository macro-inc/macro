---
pr: 9504
title: "fix(agents): persist new-conversation drafts on the Agents page"
date: 2026-11-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
severity: user-facing
source: enriched
---

# fix(agents): persist new-conversation drafts on the Agents page

[#9504](https://github.com/macro-inc/macro/pull/9504), merged 2026-11-04.

## Symptom

Unsent Agents workspace text and attachments could disappear after entering a session and returning or after reload.

## Root cause

`AgentsView` held the draft in a local signal, and `NewChatPage` did not persist attachments when its parent owned the text draft.

## Fix

`AgentsView.tsx` uses `createPersistedComposerDraft`, and `NewChatPage.tsx` persists attachments for the known account. Home uses its own attachment key, and empty launcher seeds no longer overwrite saved drafts.

## How it was found

_not recorded_

## Prevention

`NewChatPage.test.tsx` adds composer draft persistence coverage.

## Prior art

- [#6850](https://github.com/macro-inc/macro/pull/6850): Fixed draft persistence in Home and New conversation.
