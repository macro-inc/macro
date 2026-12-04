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
source: backfilled
---

# fix(external-chat): keep an older page when the timeline refreshes

[#9764](https://github.com/macro-inc/macro/pull/9764), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Clicking `Load earlier messages` in an external chat can do nothing: the button comes back and no older messages appear, and a second click works. A refetch cancels the fetch in flight, and three things refetch a chat's timeline: a send settling, a live `external_chat_changed` push, and the fallback poll. Whenever one lands during the page load, the page is dropped with no error.

It's likeliest just after sending or reacting, or in a busy chat, where pushes arrive often.

This surfaced as a CI flake in `whatsapp-linked.spec.ts:1060`, which clicks the button straight after a reaction. That failure's trace wasn't kept and it didn't reproduce in 60 local runs, so this race is the likely cause rather than a confirmed one. The race itself is confirmed by the new tests below.

## Fix

- `invalidateExternalChatMessages`: waits for an older page that's loading, then refetches. It looks again after each wait, because loading history can replace the fetch (a quote click does), and it waits at most 10 s in total, because that request has no timeout of its own. Past the limit it refetches and the page is cancelled, as it was before this change.
- `refreshExternalChatTimeline`, `refreshChat` in `sync.ts`, and the conversation's `timeline.refetch` all go through it.
- Tests, each failing without the wait: a query test (`expected ['newest'] to include 'older'`), and a functional test that holds the older page, settles a send, then releases it.
- Query tests for a hung older page and for a replaced fetch. Without the limit the first never finishes; without the second look the second loses the page.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/external-chats/index.test.ts`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
