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
source: enriched
---

# fix(email): open Spam and Trash threads instead of a 404

[#10624](https://github.com/macro-inc/macro/pull/10624), merged 2026-11-13.

## Symptom

Opening an all-spam or all-trash email thread showed HTTP 404. A mutation could commit
but report that its updated thread was unavailable, causing an optimistic rollback.

## Root cause

The GraphQL ID lookup and primary mutation reply both rendered only the All Mail
projection, which excludes threads whose messages are all in Spam or Trash.

## Fix

`crates/email/src/domain/service/previews.rs` looks up exact thread IDs in All Mail and
falls back to Spam and Trash. GraphQL writes can use the owned preview lookup for their
reply while folder lists keep their own projections.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/thread_lookup.rs` and
`src/domain/service/previews/test.rs` cover ID lookup and folder fallbacks.
`crates/graphql_email/src/mutation/test/archive.rs` updates mutation coverage.

## Prior art

- [#9077](https://github.com/macro-inc/macro/pull/9077): Excludes Spam and Trash from All Mail.
- [#9079](https://github.com/macro-inc/macro/pull/9079): Adds the Spam and Trash views that open those threads.
- [#6909](https://github.com/macro-inc/macro/pull/6909): Introduces the primary-backed mutation read.
