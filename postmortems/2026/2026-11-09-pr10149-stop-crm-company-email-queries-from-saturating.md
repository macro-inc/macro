---
pr: 10149
title: "fix(email): stop CRM company email queries from saturating the database"
date: 2026-11-09
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-f01332ffd2953142862fca68f095b2265b0586c95c965588322fb6b45b2ddf6a.json"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
severity: user-facing
source: enriched
---

# fix(email): stop CRM company email queries from saturating the database

[#10149](https://github.com/macro-inc/macro/pull/10149), merged 2026-11-09.

## Symptom

CRM company Emails requests could time out and saturate the production database, slowing other requests including mailbox sync.

## Root cause

The team-domain candidate query could run its email visibility predicate before cheap filters. Browser timeouts left the server scans running, so retries accumulated and contended on the same shared buffers.

## Fix

`email_pg_repo/dynamic/query.rs` applies the visibility check around the filtered candidate set. The check still runs before deduplication and the result limit.

## How it was found

Database activity showed hundreds of copies of the same query and widespread `BufferMapping` waits. Canceling the copies reduced CPU until new ones accumulated.

## Prevention

No new regression test added.

## Prior art

None found.
