---
pr: 0
title: "fix(documents): keep one idle session per local document storage pool"
date: 2026-12-05
area: "documents"
crates:
  - "services/document_storage_service"
paths:
  - "services/document_storage_service/src/db_pools.rs"
  - "services/document_storage_service/src/db_pools/test.rs"
  - "apps/web/tests/email-e2e/global-setup.ts"
  - "apps/web/tests/email-e2e/README.md"
severity: ci
source: written
---

# fix(documents): keep one idle session per local document storage pool

[#0](https://github.com/macro-inc/macro/pull/0). Pending merge.

## Symptom

The email browser suite on `main` failed tests at random on every shard:
waits for a saved draft, a scheduled send or a page's data ran out, and the
services logged `PoolTimedOut` and Postgres refused new sessions with "too
many clients".

## Root cause

Each end-to-end stack runs the document storage service in the local
environment, whose primary and read-only pools each kept 15 sessions open
from startup, and the stack points both pools at the same Postgres. A stack
held about 50 sessions before it served a request. CI runs 8 workers plus up
to 4 stacks started ahead, about a dozen stacks on one Postgres that allows
600 sessions, so services waited up to the 30 second acquire timeout for a
session, or were refused one.

## Fix

The local pools keep one idle session each and open more as requests need
them, up to the same 50. A waiting stack now holds about 25 sessions; one
running a test still opens about 50 while its page loads.

## How it was found

Service logs in the failing runs' artifacts showed the refusals and long
acquire waits. Locally, a Postgres allowing 100 sessions with two workers
stalled the same tests; sampling sessions by process showed the document
storage service holding about 34 of a stack's 52.

## Prevention

`db_pools/test.rs` pins the local limits next to the deployed ones. The suite's
setup and README state what a stack holds, against the 600 CI allows.

## Prior art

- #12438 capped the dev primary pool at 20 sessions a task after dev's
  Postgres ran out of memory.
- #10752 split the pools' limits by environment; the local 15-session minimum
  predates it.
