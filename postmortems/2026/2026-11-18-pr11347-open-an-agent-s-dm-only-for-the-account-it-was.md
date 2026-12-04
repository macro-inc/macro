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
source: backfilled
---

# fix(team-agents): open an agent's DM only for the account it was offered to

[#11347](https://github.com/macro-inc/macro/pull/11347), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The agent teammate's ready notice can outlive a switch to another account in the same tab, and the account can also change while the DM is being made. In either case the DM with the agent was made or opened for whichever account was signed in by then, not the one the notice was for.

## Fix

- `openTeamAgentDirectMessage` takes the account the action was offered to (by default the one signed in now). If another account is current before the request or when it returns, it makes and opens nothing, and the `team_agent.open_direct_message` span records `outcome=account_changed`. The span also records the agent's id.
- The ready notice captures its account when shown. `openAgentDirectMessage` now returns its promise; its callers start it with `fireAndForget`.
- Tests cover a notice clicked after another account signed in and an account change mid-request. The inbox navigation test drops mocks it no longer needs, and a stale comment in `notification-navigation.ts` is corrected.

Follow-up to #11297.


Tests in `computer-setup-toast.test.ts`: the two account-change cases fail before this change ([red](https://github.com/macro-inc/macro/blob/pr-assets/11347/red.log)) and pass with it ([green](https://github.com/macro-inc/macro/blob/pr-assets/11347/green.log)).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/computer-setup-toast.test.ts`
- `apps/web/src/features/notifications/tests/team-agent-ready-navigation.test.ts`

## Prior art

_not recorded_
