---
pr: 11217
title: "fix(drive): stop counting an opened email attachment as adopted"
date: 2026-11-18
area: "drive"
crates:
  - "documents"
paths:
  - ".sqlx/query-93f7ecb90fa4e297b3cca388efa1d9f184ac02ad5f2add5acdae1a7dfc8e2a07.json"
  - ".sqlx/query-e7bdf52d473ff81b5999d1d7b382247366304b56eeffbef3edcca6394400547c.json"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/outbound/pg_released_attachments.rs"
  - "crates/documents/src/outbound/pg_released_attachments/test.rs"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(drive): stop counting an opened email attachment as adopted

[#11217](https://github.com/macro-inc/macro/pull/11217), merged 2026-11-18.

## Symptom

An email attachment that someone had only opened could remain in My Files after the mail was gone.

## Root cause

The released-attachment classifier treated any second version as adoption. The PDF viewer could save modification data on open without any deliberate edit.

## Fix

In `pg_released_attachments.rs`, distinguish versions with independent content from PDF modification snapshots. Use actual placeable edits or edited activity as evidence of adoption.

## How it was found

Development cleanup results showed that the second-version rule alone kept most retained attachments.

## Prevention

`crates/documents/src/outbound/pg_released_attachments/test.rs` covers the revised adoption checks.

## Prior art

- [#10948](https://github.com/macro-inc/macro/pull/10948): It introduced the attachment release classifier and cleanup.
