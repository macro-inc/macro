---
pr: 427
title: "fix(soup): soup without email link"
date: 2025-12-02
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/Cargo.toml"
  - "rust/cloud-storage/soup/src/domain/models.rs"
  - "rust/cloud-storage/soup/src/domain/service/tests.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): soup without email link

[#427](https://github.com/macro-inc/macro/pull/427), merged 2025-12-02.

## Symptom

Soup requests failed for users without a linked email account.

## Root cause

 `get_soup_handler` and `post_soup_handler` in `soup/src/inbound/axum_router.rs` required the email link extractor to succeed, and `SoupRequest` required a link ID.

## Fix

The handlers accept `EmailLinkErr::NotFound` as a missing link and still propagate other extractor errors. `SoupRequest` stores an optional link ID so it can omit the email preview input when no account is linked.

## How it was found

_not recorded_

## Prevention

Router tests in `rust/cloud-storage/soup/src/inbound/axum_router/tests.rs` exercise the email link handling with a mock extractor result.

## Prior art

None found.
