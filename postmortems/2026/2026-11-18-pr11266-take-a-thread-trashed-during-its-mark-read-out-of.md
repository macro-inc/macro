---
pr: 11266
title: "fix(mail): take a thread trashed during its mark read out of the list"
date: 2026-11-18
area: "mail"
crates:
  - "soup_filter_cache_adapter"
  - "web"
paths:
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/tests/email-e2e/harness/list.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-thread-state.spec.ts"
  - "crates/soup_filter_cache_adapter/AGENTS.md"
  - "crates/soup_filter_cache_adapter/src/mail/reconciliation.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/reconciliation.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(mail): take a thread trashed during its mark read out of the list

[#11266](https://github.com/macro-inc/macro/pull/11266), merged 2026-11-18.

## Symptom

Trashing an open email while its mark-read write was queued could leave it listed in Inbox.

## Root cause

REST Trash required the first page to reconcile membership, but the cache adapter skipped rows with any pending optimistic projection.

## Fix

Reconcile the server's membership evidence even when the pending write only changes read state. Preserve the pending read projection without retaining the stale Inbox membership.

## How it was found

The browser Trash case failed intermittently, and holding the mark-read write reproduced it consistently.

## Prevention

Cover pending mark read in `crates/soup_filter_cache_adapter/src/mail/test/reconciliation.rs` and `apps/web/tests/email-e2e/ways-thread-state.spec.ts`.

## Prior art

None found.
