---
pr: 5944
title: "fix(inbox): unread email filter surfaces all unread threads"
date: 2026-08-26
area: "inbox"
crates:
  - "email"
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "crates/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
severity: user-facing
source: enriched
---

# fix(inbox): unread email filter surfaces all unread threads

[#5944](https://github.com/macro-inc/macro/pull/5944), merged 2026-08-26.

## Symptom

The Inbox Unread filter could mix read email threads into the results and reveal more
unread threads only as the user scrolled.

## Root cause

In `crates/email/src/outbound/email_pg_repo/dynamic/filters.rs`, `NotificationSeen`
compiled to a no-op and was omitted from the thread-literal check, so it never
constrained the candidate query.

## Fix

The email filter classifies notification state as thread-level and compiles
`NotificationSeen` against `t.is_read`.
`apps/web/src/features/next-soup/soup-view/soup-view-context.tsx` also filters
client-side inbox entities and supplies channel-thread read state.

## How it was found

A user reported mixed read and unread results in the Inbox's unread view.

## Prevention

`crates/email/src/outbound/email_pg_repo/dynamic/tests.rs` checks literal classification
and generated predicates.
`crates/email/src/outbound/email_pg_repo/test/dynamic_query.rs` tests the query against
mixed read and unread threads.

## Prior art

None found.
