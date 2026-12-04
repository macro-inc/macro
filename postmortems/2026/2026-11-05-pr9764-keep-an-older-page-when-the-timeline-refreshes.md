---
pr: 9764
title: "fix(external-chat): keep an older page when the timeline refreshes"
date: 2026-11-05
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/queries/capabilities.ts"
  - "apps/web/src/lib/queries/external-chats/index.test.ts"
  - "apps/web/src/lib/queries/external-chats/index.ts"
  - "apps/web/src/lib/queries/external-chats/sync.ts"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
severity: user-facing
source: enriched
---

# fix(external-chat): keep an older page when the timeline refreshes

[#9764](https://github.com/macro-inc/macro/pull/9764), merged 2026-11-05.

## Symptom

Load earlier messages in an external chat could finish without showing older messages, and a second click could work.

## Root cause

A send, live update, or fallback poll could refetch the infinite query while its older-page request was in progress and cancel it.

## Fix

Use `invalidateExternalChatMessages` for timeline refreshes in `queries/external-chats/`. Wait up to ten seconds for the older page before refreshing, then allow a stuck fetch to be cancelled.

## How it was found

The issue surfaced as a CI flake after a reaction in `whatsapp-linked.spec.ts`.

## Prevention

`queries/external-chats/index.test.ts` covers preserving the older page and the bounded wait. The functional spec exercises pagination after a reaction.

## Prior art

None found.
