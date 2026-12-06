---
pr: 11347
title: "fix(team-agents): open an agent's DM only for the account it was offered to"
date: 2026-11-18
area: "team-agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/computer-setup-toast.test.ts"
  - "apps/web/src/features/notifications/computer-setup-toast.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/team-agent-ready-navigation.test.ts"
  - "apps/web/src/features/settings/views/invite-agent-panel.tsx"
  - "apps/web/src/lib/core/util/open-team-agent-direct-message.ts"
severity: user-facing
source: enriched
---

# fix(team-agents): open an agent's DM only for the account it was offered to

[#11347](https://github.com/macro-inc/macro/pull/11347), merged 2026-11-18.

## Symptom

Clicking an agent-ready notification after switching accounts could open a DM in the
current account instead of the account that received the notice.

## Root cause

The notice did not capture its account, and `openTeamAgentDirectMessage` did not verify
that the account stayed current while the request was in flight.

## Fix

`apps/web/src/features/notifications/computer-setup-toast.ts` captures the account at
display time. `apps/web/src/lib/core/util/open-team-agent-direct-message.ts` checks it
before the request and again before navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications/computer-setup-toast.test.ts` covers an account
switch before clicking and while the request is pending.

## Prior art

- [#11297](https://github.com/macro-inc/macro/pull/11297): Introduces opening the new agent's DM from the notice.
