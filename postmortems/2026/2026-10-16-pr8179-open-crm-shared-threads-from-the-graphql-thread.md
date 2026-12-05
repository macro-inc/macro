---
pr: 8179
title: "fix(email): open CRM-shared threads from the GraphQL thread lookup"
date: 2026-10-16
area: "email"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "email"
  - "graphql_initiative"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/email_archive.rs"
  - "crates/complete_graph/src/schema/test/initiative.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/previews/test.rs"
  - "crates/email/src/domain/service/thread.rs"
  - "crates/graphql_initiative/src/test/soup.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(email): open CRM-shared threads from the GraphQL thread lookup

[#8179](https://github.com/macro-inc/macro/pull/8179), merged 2026-10-16.

## Symptom

Opening a CRM-shared email from a company's Emails tab returned 404 with GraphQL soup enabled.

## Root cause

The GraphQL thread lookup used inbox-scoped soup results, which could omit threads authorized through CRM or other sharing grants.

## Fix

Have the GraphQL soup loader obtain view receipts using email thread authorization and read previews by those receipts. Partition email lookups out of the general soup request and use the same reader for realtime patch hydration.

## How it was found

The PR body records a dev repro with a visible shared list row whose detail failed to load.

## Prevention

Update the GraphQL loader and `complete_graph/src/schema/test.rs` coverage for authorized threads outside the inbox, mixed batches, and receipt ordering.

## Prior art

None found.
