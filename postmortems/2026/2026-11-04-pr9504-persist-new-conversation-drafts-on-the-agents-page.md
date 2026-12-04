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
source: backfilled
---

# fix(agents): persist new-conversation drafts on the Agents page

[#9504](https://github.com/macro-inc/macro/pull/9504), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Unsent Agents new-conversation text and attachments did not come back after
opening a session and returning, or after a reload. Home already restored
its prompt. MACRO-4685.

## Fix

The Agents workspace now writes the composer through the same localStorage
store New conversation and the mobile composer already use. NewChatPage
keeps attachments in that store even when a parent owns the text draft.
Home files stay on a separate key.

```
type → persist(text, files)
leave Agents / open a session → page unmounts
return / reload → read the same keys
```

An empty launcher seed no longer overwrites a saved draft.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`

## Prior art

_not recorded_
