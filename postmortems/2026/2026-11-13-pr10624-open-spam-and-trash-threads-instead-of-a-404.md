---
pr: 10624
title: "fix(email): open Spam and Trash threads instead of a 404"
date: 2026-11-13
area: "email"
crates:
  - "complete_graph"
  - "email"
  - "graphql_email"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/previews/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_lookup.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test/archive.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/mutation_thread.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): open Spam and Trash threads instead of a 404

[#10624](https://github.com/macro-inc/macro/pull/10624), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Opening a thread from the Spam or Trash view showed the "not found" (404) screen
whenever every message in it was in that folder, whether it was read or unread, on
web and desktop. The thread view reads `user.emailThread`, and that read rendered
the thread by id through the All Mail view. Since All Mail started leaving out spam
and trash (#9077), that lookup returns `null` for these threads, so
`threadFromPage` throws `NOT_FOUND`. The Spam and Trash views (#9079) made these
threads openable, so every open from them failed.

The reply to a thread write had the same All Mail lookup (`PrimaryEmailReader`,
since #6909). Any write that left the thread outside All Mail committed on the
server and then answered "updated email thread is unavailable" (`NOT_FOUND`), and
the client rolled its optimistic change back. That covered opening an unread Spam
or Trash thread (the mark-read is rolled back while the server marks it read), mark
unread on those threads, and moving a thread to Spam or Trash from any other view.

## Fix

A thread read by id renders as All Mail shows it. When All Mail leaves it out, it
renders as its Spam row does, or failing that its Trash row. All Mail lists,
previews and counts are unchanged.

```
emailThread, soupUpdates ─► view receipts ─► get_email_thread_previews_by_receipts ─┐
mutation reply ─► get_owned_email_thread_preview (inbox ownership check) ───────────┤
                                                                                   ▼
                    thread_previews_by_id: All Mail, every id in one read
                      └─ each id All Mail missed: Spam, then Trash, one id per read
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
