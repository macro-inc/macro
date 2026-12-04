---
pr: 7608
title: "fix(channels): grant channels comment access to shared PDFs"
date: 2026-10-06
area: "channels"
crates:
  - "channels"
  - "integration_tests"
  - "local_e2e"
  - "web"
paths:
  - ".sqlx/query-1ac95ce3231ecad2ab682a8c026c7c46856c031226d176cb9078869e66b394fa.json"
  - ".sqlx/query-200c23797d6058b842c1b2e3756c8ec605652b8a249332583fcf1494ea7bf2b3.json"
  - "Cargo.lock"
  - "apps/web/src/lib/core/component/ForwardToChannel.test.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "crates/channels/Cargo.toml"
  - "crates/channels/fixtures/reference_share_documents.sql"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/channels/src/domain/reference_sharing/test.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions/test.rs"
  - "crates/integration_tests/local_e2e/tests/channel_mutations.rs"
severity: user-facing
source: enriched
---

# fix(channels): grant channels comment access to shared PDFs

[#7608](https://github.com/macro-inc/macro/pull/7608), merged 2026-10-06.

## Symptom

Sharing a PDF in a channel gave members view access, so they could not comment.

## Root cause

The channel reference policy used a generic view grant, and `ForwardToChannel` defaulted non-Markdown references to view.

## Fix

The channel repository resolves the document's file type, and `grant_level` gives PDFs comment access up to the sharer's own access. `ForwardToChannel.tsx` uses comment as the PDF default so the share flow does not override it.

## How it was found

_not recorded_

## Prevention

`channels/src/domain/reference_sharing/test.rs` covers the PDF access cap and unchanged defaults for other file types. `pg_channel_reference_share_permissions/test.rs` adds repository coverage.

## Prior art

None found.
