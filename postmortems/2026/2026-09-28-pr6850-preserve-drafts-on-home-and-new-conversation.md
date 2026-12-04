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
source: backfilled
---

# fix(agents): preserve drafts on Home and New conversation

[#6850](https://github.com/macro-inc/macro/pull/6850), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unsent drafts disappear when the composer unmounts during navigation. Persist New conversation text and attachments with the same localStorage mechanism used by channel inputs, and persist Home’s separately controlled agent-input text under its own key.

Home previously bypassed the New conversation draft setter, so the original fix did not cover Home → agent session → Home. Home now saves through the shared helper. Sending or clearing removes that surface’s text draft, and suggestions that resolve after leaving Home cannot overwrite a newer saved draft.

Validation:
- 29 focused tests pass, including regression tests that failed before the Home fix and the stale-suggestion guard.
- TypeScript passes with an 8 GiB Node heap; `just check` passes.
- Browser: Home → existing agent session → Home retains text; Home reload retains text; clearing stays cleared after navigation.

Rebased onto current main. Home attachment persistence is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/primitives/composer-draft.test.ts`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/home/home-agent-composer.test.tsx`

## Prior art

_not recorded_
