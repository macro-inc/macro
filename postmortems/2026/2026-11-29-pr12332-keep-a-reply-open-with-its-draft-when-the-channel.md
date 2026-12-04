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
source: enriched
---

# fix(channels): keep a reply open with its draft when the channel opens again

[#12332](https://github.com/macro-inc/macro/pull/12332), merged 2026-11-29.

## Symptom

Returning to a channel by the sidebar, phone list, or reload could hide an unsent reply even though its draft still existed.

## Root cause

The reply-open state and mobile binding lived in memory or the split history entry. A fresh channel mount had no association between the stored draft and its composer.

## Fix

`Channel.tsx` restores desktop reply boxes based on stored thread drafts. On touch it restores the saved target binding when that reply still has draft text or files.

## How it was found

_not recorded_

## Prevention

The channel `Channel/tests/reply-target-storage.test.ts`, `thread-manager.test.ts`, and `Input/tests/stored-draft.test.ts` suites cover restoration. `apps/web/tests/channels-e2e/composer.spec.ts` exercises it through navigation.

## Prior art

- [#11271](https://github.com/macro-inc/macro/pull/11271): Addressed stored channel drafts across tabs.
