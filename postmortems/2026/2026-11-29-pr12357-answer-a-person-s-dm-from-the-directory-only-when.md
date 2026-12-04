---
pr: 12357
title: "fix(channels): answer a person's DM from the directory only when no removal can be missing"
date: 2026-11-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/channel/Call/tests/start-channel-call-roster.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.test.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/util/open-direct-message.test.ts"
  - "apps/web/src/lib/core/util/open-direct-message.ts"
  - "apps/web/src/lib/queries/channel/directory-core.ts"
  - "apps/web/src/lib/queries/channel/directory.test.tsx"
  - "apps/web/src/lib/queries/channel/directory.ts"
  - "apps/web/src/lib/queries/channel/get-or-create-dm.ts"
  - "apps/web/src/lib/queries/channel/tests/direct-message-with-person.test.ts"
  - "apps/web/src/lib/queries/channel/tests/existing-direct-message.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(channels): answer a person's DM from the directory only when no removal can be missing

[#12357](https://github.com/macro-inc/macro/pull/12357), merged 2026-11-29.

## Symptom

Opening a direct message from a person could reopen a removed conversation or select a self-DM or a conversation the viewer had left.

## Root cause

`existingDirectMessage` trusted a complete directory after a one-time current signal, even when removals might have been missed. Matching also lacked viewer membership checks.

## Fix

The directory exposes `removalsCurrent()` and `existingDirectMessage` uses its cached answer only when removals are current. `directMessageWithPerson` excludes self and checks viewer participation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/channel/tests/direct-message-with-person.test.ts` and `existing-direct-message.test.ts` cover matching and fallback. `directory.test.tsx` covers freshness.

## Prior art

- [#11842](https://github.com/macro-inc/macro/pull/11842): Enabled resolving a person's direct message from the channel directory.
