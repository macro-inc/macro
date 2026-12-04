---
pr: 2628
title: "fix(search): precise email-address highlighting"
date: 2026-04-16
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails/test.rs"
  - "rust/cloud-storage/opensearch_client/src/search/model/mod.rs"
  - "rust/cloud-storage/opensearch_client/src/search/model/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): precise email-address highlighting

[#2628](https://github.com/macro-inc/macro/pull/2628), merged 2026-04-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Searching for `@hutch` (which expands to `user@example.com`) produced a valid recipient highlight but a bogus content highlight: `macro.com` was being highlighted inside unrelated addresses like `user@example.com`. Two fixes:

- **`emails.rs::build_simple_query_string`** — Wrap email-like terms (containing `@`) in quotes so `simple_query_string` treats them as a phrase. The `standard` analyzer tokenizes `user@example.com` into `[hutch, macro.com]`; without phrase semantics the content highlighter matches those tokens anywhere they appear, so `macro.com` lit up inside other addresses. Keyword fields (`recipients`, `sender`, etc.) are unaffected — single-token keywords match phrase queries the same way.
- **`model::merge_highlights_across_at`** — The `plain` highlighter wraps each matched token individually, producing `<macro_em>hutch</macro_em>@<macro_em>macro.com</macro_em>`. Post-process content fragments (via `normalize_highlight_fragment`) to collapse `</macro_em>@<macro_em>` back into a single span so the address reads as one highlight. Switching highlighter types to fix this at the index level is more invasive and costs the perf we get from `plain`, so doing it in Rust is the simpler path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
