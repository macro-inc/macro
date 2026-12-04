---
pr: 4647
title: "fix(email): stop html2text panics from crashing search indexing workers"
date: 2026-07-09
area: "email"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_utils/Cargo.toml"
  - "rust/cloud-storage/email_utils/src/body_parsed.rs"
  - "rust/cloud-storage/email_utils/src/body_parsed/test.rs"
  - "rust/cloud-storage/workspace-hack/Cargo.toml"
severity: user-facing
source: enriched
---

# fix(email): stop html2text panics from crashing search indexing workers

[#4647](https://github.com/macro-inc/macro/pull/4647), merged 2026-07-09.

## Symptom

Email search workers crashed with `capacity overflow` while parsing some HTML tables, taking other messages in the same batch with them. About 130,000 email events reached the dead-letter queue.

## Root cause

The 0.15 HTML-to-text renderer could underflow its width calculation for an overhanging table span. `html_to_plaintext` did not contain renderer panics.

## Fix

`email_utils/Cargo.toml` upgrades the renderer to 0.16.5, which addresses the underflow. `body_parsed.rs` catches and logs conversion panics and treats the body as unparseable so the worker can continue.

## How it was found

Production worker panic logs and the search-event dead-letter queue showed the failure.

## Prevention

`rust/cloud-storage/email_utils/src/body_parsed/test.rs` adds `test_rowspan_overhang_does_not_panic` and conversion coverage.

## Prior art

None found.
