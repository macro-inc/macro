---
pr: 12332
title: "fix(channels): keep a reply open with its draft when the channel opens again"
date: 2026-11-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/reply-target-storage.ts"
  - "apps/web/src/features/channel/Channel/tests/reply-target-storage.test.ts"
  - "apps/web/src/features/channel/Channel/tests/thread-manager.test.ts"
  - "apps/web/src/features/channel/Channel/thread-manager.ts"
  - "apps/web/src/features/channel/Channel/unified-input-manager.ts"
  - "apps/web/src/features/channel/Input/shared-draft.ts"
  - "apps/web/src/features/channel/Input/stored-draft.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-view.test.ts"
  - "apps/web/src/features/channel/Input/tests/stored-draft.test.ts"
  - "apps/web/src/features/channel/Input/utils/persistence.ts"
  - "apps/web/src/lib/core/auth/clear-composer-storage.test.ts"
  - "apps/web/src/lib/core/auth/clear-composer-storage.ts"
  - "apps/web/tests/channels-e2e/composer.spec.ts"
  - "apps/web/tests/channels-e2e/harness/channel.ts"
  - "apps/web/tests/channels-e2e/harness/messages.ts"
  - "apps/web/tests/channels-e2e/ledger/inventory.tsv"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep a reply open with its draft when the channel opens again

[#12332](https://github.com/macro-inc/macro/pull/12332), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

A reply someone had started writing disappeared from view when they left the channel and came back. The text itself was stored per thread, but whether the reply was open lived only in memory and in the split's history entry. Any way back that isn't Back/Forward within the same split (another conversation from the sidebar, another view and back to Chat, the phone's conversation list, a reload) mounted the channel fresh:

- desktop: the inline reply box under the message was closed;
- touch: the composer was no longer replying to the message, so it showed the channel's own (empty) draft.

The draft came back only if the person pressed Reply on the same message again. The top-level composer draft was not affected, and switching the channel's own tabs or browser tabs already kept the reply.

## Fix

```
open channel ──► thread state / reply binding
                  │
                  ├─ history snapshot for this entry?  ── yes ─► use it (unchanged)
                  │
                  └─ no ─► desktop: open the reply box of each thread whose reply has a stored draft
                           touch:   restore the stored binding for this channel, if its reply still has a draft
```

A reply's draft (text or files) is already stored under one key per thread, shared by the inline and the unified reply input, so "is there a draft" decides whether the reply comes back. Sending or discarding the draft therefore also stops it from coming back.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/reply-target-storage.test.ts`
- `apps/web/src/features/channel/Channel/tests/thread-manager.test.ts`
- `apps/web/src/features/channel/Input/tests/create-input-view.test.ts`
- `apps/web/src/features/channel/Input/tests/stored-draft.test.ts`
- `apps/web/src/lib/core/auth/clear-composer-storage.test.ts`
- `apps/web/tests/channels-e2e/composer.spec.ts`
- `apps/web/tests/channels-e2e/harness/channel.ts`
- `apps/web/tests/channels-e2e/harness/messages.ts`
- `apps/web/tests/channels-e2e/ledger/inventory.tsv`

## Prior art

_not recorded_
