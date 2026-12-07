---
pr: 14205
title: "fix(channels): name an agent teammate in full in its DM's composer"
date: 2026-12-06
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/core/composer-name.test.ts"
  - "apps/web/src/features/channel/core/composer-name.ts"
  - "apps/web/src/features/channel/views/pending-direct-message.tsx"
  - "apps/web/src/features/settings/views/team-agent-dm-status.tsx"
  - "postmortems/2026/2026-12-06-pr14205-name-an-agent-teammate-in-full-in-its-dm-s-composer.md"
severity: user-facing
source: written
---

# fix(channels): name an agent teammate in full in its DM's composer

[#14205](https://github.com/macro-inc/macro/pull/14205), merged 2026-12-06.

## Symptom

In a DM with an agent teammate named "QA Teammate", the composer read "Type @ to share with QA".

## Root cause

A 1:1 DM's composer placeholder shortens a two-word name to its first word (#5387), which suits a person's "First Last". An agent teammate's name went through the same rule; the pending DM's composer had its own copy of it.

## Fix

`directMessageComposerName` names the other side of a 1:1 DM: a person by first name, an agent teammate by its whole name. The channel view passes whether the DM's other side is an agent account (`useTeamAgentDm().agentUserId`), the pending DM whether its recipient is.

## How it was found

Dev QA of an agent teammate's DM (MACRO-7204).

## Prevention

Unit tests for `directMessageComposerName` cover an agent's two-word name and a person's. Name paths written for people need an agent teammate case.

## Prior art

- [#13295](https://github.com/macro-inc/macro/pull/13295): a teammate DM's name comes from the team's agents through `useConversationName`, which this placeholder already reads.
- [#13534](https://github.com/macro-inc/macro/pull/13534): another place an agent teammate was named as a person.
