---
pr: 6676
title: "fix(inbox): allow marking agent-session (AI) notifications done"
date: 2026-09-21
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts"
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
severity: user-facing
source: enriched
---

# fix(inbox): allow marking agent-session (AI) notifications done

[#6676](https://github.com/macro-inc/macro/pull/6676), merged 2026-09-21.

## Symptom

Agent session notifications could not be marked done from Inbox.

## Root cause

`makeMarkDoneAction` excluded `agent_session`. The notification entity mapper also lacked the GraphQL tag needed for entity-scoped updates.

## Fix

`make-mark-done-action.ts` enables the action on agent-session rows, and `entity-mutations.ts` maps them to `AGENT_SESSION`. `user-notifications.ts` maps incoming notifications back to the Soup tag so a later notification can restore the row.

## How it was found

A user reported that agent session notifications could not be marked done.

## Prevention

`make-mark-done-action.test.ts` covers action eligibility. The notification tests `entity-mutations.test.ts` and `user-notifications.test.tsx` cover entity mapping and restoring an agent-session row.

## Prior art

- [#6343](https://github.com/macro-inc/macro/pull/6343): Introduced the agent-session notifications.
- [#5741](https://github.com/macro-inc/macro/pull/5741): Added the entity notification endpoints used by the mark-done path.
