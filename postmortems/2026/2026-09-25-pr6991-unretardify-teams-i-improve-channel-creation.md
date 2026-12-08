---
pr: 6991
title: "fix(teams): unretardify teams (i) - improve channel creation"
date: 2026-09-25
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/user/combinedRecipient.ts"
  - "apps/web/src/lib/core/util/destination.ts"
  - "apps/web/src/lib/queries/agents/agents.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(teams): unretardify teams (i) - improve channel creation

[#6991](https://github.com/macro-inc/macro/pull/6991), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Rework `CreateChannelModal.tsx` with a shared recipient selector and support for inviting agents. The channel creation flow also wires participant, bot, and channel update mutations.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
