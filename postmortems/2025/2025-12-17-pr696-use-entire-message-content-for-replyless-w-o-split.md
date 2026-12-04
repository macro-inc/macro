---
pr: 696
title: "fix(email-service): Use entire message content for replyless w/o split"
date: 2025-12-17
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/html_parser.rs"
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/mod.rs"
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/testdata/test-1/body_replyless.html"
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/testdata/test-1/full.html"
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/testdata/test-5/body_replyless.html"
  - "rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/testdata/test-5/full.html"
severity: user-facing
source: enriched
---

# fix(email-service): Use entire message content for replyless w/o split

[#696](https://github.com/macro-inc/macro/pull/696), merged 2025-12-17.

## Symptom

HTML email without a reply separator lost styles defined before its `<body>` when displayed using the replyless version.

## Root cause

The no-splitter branch of `extract_reply_html` in `html_parser.rs` returned the inner HTML of the selected body.

## Fix

`extract_reply_html` now returns the original `html_content` when there is no splitter. The fallback preserves styles and other markup outside the body.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/models_email/src/email/service/body_parsing/body_replyless/mod.rs` adds `test_extract_message_reply_test_5` with fixtures that retain styles ahead of the body.

## Prior art

None found.
