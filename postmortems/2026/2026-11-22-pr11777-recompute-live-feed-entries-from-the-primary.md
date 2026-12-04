---
pr: 11777
title: "fix(work-feed): recompute live feed entries from the primary"
date: 2026-11-22
area: "work-feed"
crates:
  - "attention_feed"
  - "document_storage_service"
  - "graphql_notification_inbox"
  - "graphql_work_feed"
  - "notification_inbox"
  - "soup"
  - "work_feed"
paths:
  - "crates/attention_feed/AGENTS.md"
  - "crates/attention_feed/src/domain/models.rs"
  - "crates/attention_feed/src/domain/models/test.rs"
  - "crates/attention_feed/src/domain/reader.rs"
  - "crates/attention_feed/src/domain/reader/test.rs"
  - "crates/attention_feed/src/outbound/soup.rs"
  - "crates/attention_feed/src/outbound/soup/test.rs"
  - "crates/attention_feed/src/test_support.rs"
  - "crates/graphql_notification_inbox/src/mutations.rs"
  - "crates/graphql_work_feed/src/mutations.rs"
  - "crates/notification_inbox/src/domain/service.rs"
  - "crates/notification_inbox/src/domain/service/test.rs"
  - "crates/notification_inbox/src/domain/service/unread.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/attention.rs"
  - "crates/soup/src/outbound/pg_soup_repo/attention/own_work_latest.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/own_work_latest_only.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/pending_only_thread.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/candidate_gates.rs"
  - "crates/soup/src/outbound/pg_soup_repo/notified.rs"
  - "crates/work_feed/src/domain/service.rs"
  - "crates/work_feed/src/domain/service/test.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(work-feed): recompute live feed entries from the primary

[#11777](https://github.com/macro-inc/macro/pull/11777), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Home (the work feed) and the notification inbox recompute an entry when a live event arrives, and return a recomputed entry from undo, "seen" and the inbox's single-notification done. Those recomputes read their Soup candidates through the read replica, while the Soup patch that announces the same change is hydrated from the primary. The recomputed entry carries the whole entity, so a client that had just applied the patch (a channel's new member, a rename) wrote the replica's older copy back over it in its normalized cache. The change stayed hidden until the next reload or patch.

Measured on a local stack whose replica lags the primary by 2 s, with two viewers of one channel open, over six rounds of rename, add member and remove member: without this change one viewer's page never showed the change (2 rounds) or showed it and went back to the older copy within 10 s (4 rounds); with it, both pages showed every change within 2.4 s and kept it.

Once recomputes read the primary, a viewer can be shown an item or an inbox row before the replica has it. Done and seen looked up the rows they act on on the replica, so on a lagging replica they found nothing of such a row, returned success and acknowledged none of its notifications. They now read those rows from the primary too.

Moving recomputes to the primary made their cost matter there. Under thread-scoped keying (Home) a recompute of a few items still read every pending notification of the viewer's and walked the viewer's whole activity history, then kept the items it asked for: on a viewer with 70,000 pending notifications and 20,000 own edits, 395–700 ms and about 285,000 buffers for one key, and 555–840 ms and about 290,000 for 200 (r5 in the database review), as much as a whole page. This PR bounds those reads by the items recomputed before moving them. Two of the access gates those reads share with pages could also, under stale statistics, scan every channel's messages or probe grants once per source the viewer has, and the channel-thread gate walked the viewer's memberships for each thread root until it met the root's channel. Each now looks a key up by its own id.

This must deploy before the web change that reads channels from the normalized cache instead of the REST list (https://github.com/macro-inc/macro/pull/11829): that list then shows whatever the cache holds, so a stale feed entry would hide the viewer's channel changes there too.

## Fix

```
live event / undo / seen / done ──> FeedReader::current(keys, read = Committed)
(the rows done and seen act on,
 and the entries they return)
                                         │
                       SoupCandidateSource::with_committed_reads(primary Soup)
                                         │
              attention query with `only` = the recomputed keys (5 s timeout)
                ├─ pending:  per key, its own notifications
                │     channel / document / …  idx_user_notification_viewer_entity, newest first
                │     thread (ThreadScoped)   notifications naming it (idx_notification_secondary_event_type_id, fenced)
                │                             + one primary-key probe each for the viewer's row
                └─ own work: per key, its latest own event (idx_activity_events_subject_entity)

pages, unread counts, bulk clears ──> read = Replica ──> replica Soup (unchanged)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/attention_feed/src/test_support.rs`

## Prior art

_not recorded_
