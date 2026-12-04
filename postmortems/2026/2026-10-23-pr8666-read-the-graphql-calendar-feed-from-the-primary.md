---
pr: 8666
title: "fix(calendar): read the GraphQL calendar feed from the primary"
date: 2026-10-23
area: "calendar"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(calendar): read the GraphQL calendar feed from the primary

[#8666](https://github.com/macro-inc/macro/pull/8666), merged 2026-10-23.

## Symptom

After accepting a calendar join request, the open event details could retain the old attendee count.

## Root cause

GraphQL calendar deltas read a replica. A refresh issued at commit time could query before the replica saw the write and return an empty delta.

## Fix

`services/document_storage_service/src/server.rs` supplies the primary pool for calendar changes and occurrence ranges. The post-commit delta and subsequent range reads can see the new attendee.

## How it was found

Development logs showed the attendee write succeeded while the displayed count stayed stale, and database metrics showed replica lag.

## Prevention

No new regression test added.

## Prior art

- [#7962](https://github.com/macro-inc/macro/pull/7962): Earlier fix reading realtime hydration from the primary to avoid replica lag.
