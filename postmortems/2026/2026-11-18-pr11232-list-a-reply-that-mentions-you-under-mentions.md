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
source: enriched
---

# fix(notifications): list a reply that mentions you under Mentions

[#11232](https://github.com/macro-inc/macro/pull/11232), merged 2026-11-18.

## Symptom

Filtering the notifications inbox by Mentions could hide a thread reply that mentioned the user. Similar overlap affected Replies and Comments.

## Root cause

Inbox membership used only the row's primary kind, even when notifications in a grouped row also matched another kind.

## Fix

Add `also_listed_as` to inbox rows and expose it as `alsoListedAs` in GraphQL. Use any matching kind when listing, delivering updates, or clearing rows.

## How it was found

_not recorded_

## Prevention

Update `notification_inbox` row and repository tests for overlapping kinds and the GraphQL fixture for the new field.

## Prior art

None found.
