---
pr: 11297
title: "fix(team-agents): open a new agent's real DM, so its greeting shows"
date: 2026-11-18
area: "team-agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/queries/direct-message.ts"
  - "apps/web/src/features/notifications/computer-setup-toast.test.ts"
  - "apps/web/src/features/notifications/computer-setup-toast.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/team-agent-ready-navigation.test.ts"
  - "apps/web/src/lib/core/util/open-team-agent-direct-message.ts"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "apps/web/src/lib/queries/channel/get-or-create-dm.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(team-agents): open a new agent's real DM, so its greeting shows

[#11297](https://github.com/macro-inc/macro/pull/11297), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

After adding an agent teammate, from the ready toast's **Message**, and from the ready notification in the inbox, the app opened a DM that only the viewer's first message would create (`pending-dm-<id>`). An agent says hi first, so its greeting went to a real DM that the open view never switched to: the conversation stayed on "Say hello", and reloading lost it ("Select a conversation").

## Fix

- `openTeamAgentDirectMessage` is the one path for all three entry points: it gets or creates the real DM (`POST /channels/get_or_create_dm`) and opens that channel, so the greeting arrives in the conversation on screen and survives a reload.
- If the DM can't be opened, a "Couldn't open the conversation. Try again." toast says so and the `team_agent.open_direct_message` span records `outcome=failed`; nothing opens in its place.
- `getOrCreateDirectMessageChannel` is shared with the form share's `directMessageWith`. People's DMs keep the create-on-first-message behaviour; the Settings and Channels walkthroughs note agent teammates as the exception.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/computer-setup-toast.test.ts`
- `apps/web/src/features/notifications/tests/team-agent-ready-navigation.test.ts`

## Prior art

_not recorded_
