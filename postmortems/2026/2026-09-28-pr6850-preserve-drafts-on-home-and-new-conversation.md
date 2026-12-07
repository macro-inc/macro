---
pr: 6850
title: "fix(agents): preserve drafts on Home and New conversation"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/primitives/composer-draft.test.ts"
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/home/home-agent-composer.test.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): preserve drafts on Home and New conversation

[#6850](https://github.com/macro-inc/macro/pull/6850), merged 2026-09-28.

## Symptom

Unsent drafts disappeared when the Home or New conversation composer remounted after navigation.

## Root cause

New conversation composer data was held in component state, and Home managed its text outside the New conversation setter.

## Fix

Persist New conversation text and attachments and save Home text under its own key using `createPersistedComposerDraft`. Clear saved text on send or explicit clear and keep stale suggestion callbacks from replacing a newer Home draft.

## How it was found

The PR body records the Home-to-session-to-Home navigation case and regression tests that failed before the fix.

## Prevention

Add coverage in `agents-view/primitives/composer-draft.test.ts`, `agents-view/views/NewChatPage.test.tsx` and `home/home-agent-composer.test.tsx`.

## Prior art

None found.
