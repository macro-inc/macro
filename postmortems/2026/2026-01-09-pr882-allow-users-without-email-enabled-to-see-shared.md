---
pr: 882
title: "fix(email-service): Allow users without email enabled to see shared threads"
date: 2026-01-09
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email/src/inbound/axum/axum_impls.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/mod.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Allow users without email enabled to see shared threads

[#882](https://github.com/macro-inc/macro/pull/882), merged 2026-01-09.

## Symptom

A user without a linked mailbox received a 404 when opening an email thread shared with them.

## Root cause

Get Thread inherited middleware that required an email `Link` before the handler could check shared-thread access.

## Fix

`threads/mod.rs` registers Get Thread outside the routes that require a link, and `get.rs` uses `OptionalEmailLinkExtractor`. Without a mailbox link, the handler checks access using the authenticated user ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#370](https://github.com/macro-inc/macro/pull/370): previously changed Get Thread behavior for shared threads.
