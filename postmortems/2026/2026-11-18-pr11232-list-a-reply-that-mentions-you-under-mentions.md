---
pr: 11232
title: "fix(notifications): list a reply that mentions you under Mentions"
date: 2026-11-18
area: "notifications"
crates:
  - "complete_graph"
  - "graphql_notification_inbox"
  - "notification_inbox"
paths:
  - "crates/complete_graph/src/schema/test/notification_inbox.rs"
  - "crates/graphql_notification_inbox/src/objects.rs"
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/models.rs"
  - "crates/notification_inbox/src/domain/models/test.rs"
  - "crates/notification_inbox/src/domain/rows.rs"
  - "crates/notification_inbox/src/domain/rows/test.rs"
  - "crates/notification_inbox/src/domain/service/test.rs"
  - "docs/agent-guide/notifications.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(notifications): list a reply that mentions you under Mentions

[#11232](https://github.com/macro-inc/macro/pull/11232), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The notifications inbox listed each row only under its own kind, so a thread whose reply mentions you (a thread row) vanished under the Mentions filter unless Replies was also on; the same overlap hid a mention's thread with replies under Replies, and an entity's comments that mention you under Comments. Rows now carry the other kinds their notifications also are (`also_listed_as`, exposed on the GraphQL row as `alsoListedAs`), and pages, live changes and clears list a row when any of its kinds is selected, so a clear of a kind takes such a row whole; row types and how rows look are unchanged. The web app's optimistic clear starts reading `alsoListedAs` in a follow-up PR once this has deployed, since a server without the field would reject the inbox query; until then such a row leaves when the server's clear lands rather than at once.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
