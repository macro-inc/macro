---
pr: 5459
title: "fix(documents): guard EditDocument on content location"
date: 2026-08-07
area: "documents"
crates:
  - "documents"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/documents/src/inbound/toolset/edit_document.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
severity: user-facing
source: enriched
---

# fix(documents): guard EditDocument on content location

[#5459](https://github.com/macro-inc/macro/pull/5459), merged 2026-08-07.

## Symptom

Calling EditDocument on an object-storage document could stall at initial sync and return an opaque 502.

## Root cause

`EditDocument` forwarded the ID to an editing worker that expects a collaborative Loro document, without first enforcing the document type the worker supports.

## Fix

`crates/documents/src/inbound/toolset/edit_document.rs` checks the accessible document before dispatch and documents that the tool edits Markdown. Unsupported documents receive a tool error before the worker starts.

## How it was found

The PR body records the initial-sync timeout and HTTP 502 from editing an object-storage document.

## Prevention

`crates/documents/src/inbound/toolset/edit_document/test.rs` adds coverage for the edit tool's document checks.

## Prior art

None found.
