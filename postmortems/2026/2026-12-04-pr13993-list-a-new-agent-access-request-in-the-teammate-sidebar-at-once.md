---
pr: 13993
title: "fix(web): list a new agent access request in the teammate sidebar at once"
date: 2026-12-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/tests/notification-updates.test.ts"
  - "apps/web/src/features/notifications/use-notification-updates.ts"
  - "apps/web/src/features/passwords/primitives/agent-decisions.ts"
  - "apps/web/src/features/passwords/queries/agent-requests.ts"
severity: user-facing
source: written
---

# fix(web): list a new agent access request in the teammate sidebar at once

[#13993](https://github.com/macro-inc/macro/pull/13993), merged 2026-12-04.

## Symptom

When an agent teammate asked for access to a password item, its teammate
sidebar's Access pane did not show the request until the pane read again;
Passwords' item pane showed it at once.

## Root cause

The `password_access_requested` handler in `use-notification-updates.ts`
invalidated only `passwordKeys.agentRequests` (an item's agents). The Access
pane reads `passwordKeys.agentAccess` (an agent's items), added later by
#13878, whose decision primitive invalidated both families with its own copy
of the keys; the notification handler was not updated.

## Fix

`invalidateAgentAccessStates` in `passwords/queries/agent-requests.ts` owns
both key families. The decision primitive calls it for its scope and the
notification handler for every scope.

## How it was found

Code reading during a cleanup audit of the merged #13878.

## Prevention

One helper owns the set of keys, so a third view of these states is added in
one place. A unit test asserts the notification rereads both families.

## Prior art

- [#9626](https://github.com/macro-inc/macro/pull/9626): a notification refreshed one view of an entity but not a second list of it.
- [#12807](https://github.com/macro-inc/macro/pull/12807): a view fed by a realtime signal must be wired to it explicitly.
- [#5210](https://github.com/macro-inc/macro/pull/5210): `use-notification-updates.ts` is the one map from notification type to cache keys, so every family must be listed there.
- [#1981](https://github.com/macro-inc/macro/pull/1981): the opposite failure, over-broad invalidation; this fix names the two families rather than the `passwords` prefix.
