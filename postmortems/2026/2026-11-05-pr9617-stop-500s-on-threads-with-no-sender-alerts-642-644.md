---
pr: 9617
title: "fix(email-search): stop 500s on threads with no sender (alerts 642/644)"
date: 2026-11-05
area: "email-search"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-65534e2c228491519d074a22ad62454a831e54f54cd77a582dc1f8d386103706.json"
  - ".sqlx/query-d47de9234302e9f1e022748731c4bc4400c9aa390e0e020f8674c63861917e7e.json"
  - ".sqlx/query-ef419a492910d146d323a17fb15745fc39a407f5f96c27fe929aee41e39cb9d5.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/messages/get.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
severity: user-facing
source: backfilled
---

# fix(email-search): stop 500s on threads with no sender (alerts 642/644)

[#9617](https://github.com/macro-inc/macro/pull/9617), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Alerts 642 and 644 (`[PROD] GraphQL soup: cloud-storage-service target group 5xx`): since 20:25 UTC some `POST /dss/search` requests return 500. Every failure logs `Failed to fetch thread summary info: error occurred while decoding column 8: unexpected null; try decoding as an Option` in `email_db_client::user_history`, followed by `internal error` from `enrich_emails` and `enrich_search_response`.

Column 8 of `get_thread_summary_info` is `latest_msg.sender`, which is `c.email_address` read through `LEFT JOIN email_contacts` inside the `LATERAL` subquery for the thread's latest message. `email_messages.from_contact_id` is nullable and `ON DELETE SET NULL`, so a latest message with no sender contact yields NULL. SQLx infers nullability from the source table (`email_address` is `NOT NULL`) and can't see the join inside the lateral subquery, so the cached metadata typed `sender` as non-null. `pretty_sender` was forced with `!`. The first such row fails the whole `fetch_all`, so one bad thread 500s every search that matches it. The bug has been latent since the query was written. The sibling `get_message_sender_and_pretty_sender`, which runs in the same enrichment for message hits, forces `"sender!"` on the same `LEFT JOIN` and fails the same way.

Nothing deployed near 20:25 UTC. The last production release finished at 03:36 UTC and the last service deploy at 05:35 UTC. No PostHog flag or experiment changed between 18:00 and 20:50 UTC. The error spans begin at 20:25:48 with none in the previous 48 hours, all from a single account. Three thread ids appear in every failing call and never in a successful one, so the trigger is that account's searches matching threads whose latest message has no sender contact.

## Fix

```
before: row with NULL sender ──▶ decode error ──▶ whole batch Err ──▶ enrich_emails Err ──▶ 500
after:  row with NULL sender ──▶ Option::None ──▶ thread kept, sender "" + warn(thread_id)
        message with no contact ─▶ left out of sender map ──▶ search uses the sender on the index hit
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
