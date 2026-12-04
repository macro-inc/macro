---
pr: 10743
title: "fix(agents): keep both Agents composers on one unsent draft"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/primitives/composer-draft.test.ts"
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/primitives/session-composer-draft.test.ts"
  - "apps/web/src/features/block-agent/primitives/session-composer-draft.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): keep both Agents composers on one unsent draft

[#10743](https://github.com/macro-inc/macro/pull/10743), merged 2026-11-13.

## Symptom

Switching between Agents composers could replace newer unsent text or retain an attachment removed on the other surface.

## Root cause

Both composers wrapped the same persisted draft in independent signals and could write stale editor state when remounted or shown again.

## Fix

`composer-draft.ts` shares the text and attachment state between consumers. `ChatComposer.tsx` suppresses editor echoes when initializing from a host draft so stale normalization does not overwrite it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/primitives/composer-draft.test.ts` and `components/ChatComposer.test.tsx` cover shared draft behavior and editor feedback.

## Prior art

None found.
