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
source: enriched
---

# fix(team-agents): open a new agent's real DM, so its greeting shows

[#11297](https://github.com/macro-inc/macro/pull/11297), merged 2026-11-18.

## Symptom

Opening a new agent teammate from its ready toast or notification could show Say hello while the agent's greeting appeared in a different conversation.

## Root cause

The ready actions opened a pending DM whose channel would only be created by the viewer's first send.

## Fix

`openTeamAgentDirectMessage` gets or creates the real channel before opening it. The ready navigation entry points share that helper and display a failure toast if the channel cannot open.

## How it was found

_not recorded_

## Prevention

`computer-setup-toast.test.ts` and `team-agent-ready-navigation.test.ts` cover the ready entry points.

## Prior art

- [#9341](https://github.com/macro-inc/macro/pull/9341): Introduced pending DM creation on first send.
