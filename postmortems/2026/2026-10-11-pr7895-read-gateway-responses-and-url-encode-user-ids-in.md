---
pr: 7895
title: "fix(contacts): read gateway responses and URL-encode user ids in invalidation calls"
date: 2026-10-11
area: "contacts"
crates:
  - "contacts"
paths:
  - "Cargo.lock"
  - "crates/contacts/Cargo.toml"
  - "crates/contacts/src/outbound/gateway.rs"
  - "crates/contacts/src/outbound/gateway/test.rs"
severity: user-facing
source: enriched
---

# fix(contacts): read gateway responses and URL-encode user ids in invalidation calls

[#7895](https://github.com/macro-inc/macro/pull/7895), merged 2026-10-11.

## Symptom

Contact invalidation requests could fail on a reused HTTP/2 connection or return HTTP 404 for an ID containing a slash.

## Root cause

`ConnectionGatewayNotifier::invalidate_contacts` returned without draining the response body and interpolated the raw user ID into the URL path.

## Fix

`gateway.rs` reads response bodies for success and error responses and encodes the user ID as one path segment. This allows sequential requests to reuse the connection.

## How it was found

Gateway error logs showed the connection failures and 404 responses.

## Prevention

`crates/contacts/src/outbound/gateway/test.rs` checks path encoding and sequential connection reuse.

## Prior art

None found.
