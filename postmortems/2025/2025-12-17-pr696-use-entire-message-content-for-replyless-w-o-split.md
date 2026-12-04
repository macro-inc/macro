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
source: backfilled
---

# fix(email-service): Use entire message content for replyless w/o split

[#696](https://github.com/macro-inc/macro/pull/696), merged 2025-12-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If we attempt to generate a `body_replyless` for an email message and no splitter is found that signifies there are replies to be removed, we should use the entire email html as the `body_replyless`, including any style tags above the `<body>` of the email. Previously, we were only using the html content within the `<body>` in this case.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
