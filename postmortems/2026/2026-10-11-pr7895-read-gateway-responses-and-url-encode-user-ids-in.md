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
source: backfilled
---

# fix(contacts): read gateway responses and URL-encode user ids in invalidation calls

[#7895](https://github.com/macro-inc/macro/pull/7895), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

**GOAWAY `too_many_data_frames`.** The workspace pins h2 0.4.16, which includes the RUSTSEC-2026-0258 mitigation (bumped in #5712). That version charges each small DATA frame (under 256 bytes) against a per-connection budget of 25,600, and refunds the cost only when the caller actually reads the frame (`poll_data`). Frames on a dropped response are charged and never refunded. `invalidate_contacts` called `.error_for_status()?` and dropped every `{"receipts":[]}` body (15 bytes, so 241 budget each). After about 106 calls the client sends itself `GOAWAY(ENHANCE_YOUR_CALM)`, failing every request in flight on that pooled connection. h2 0.4.20 fixes this upstream: it refunds cleared buffers and doesn't charge END_STREAM frames.

**404s.** The gateway route is `/message/send/{entity_type}/{entity_id}`. A raw `/` inside the id adds path segments, so the route doesn't match.

## Fix

contacts-service's `ConnectionGatewayNotifier::invalidate_contacts` (`crates/contacts/src/outbound/gateway.rs`) fails for two separate reasons. This PR fixes both:

1. **Unread response bodies get the HTTP/2 connection killed by our own client.** This accounts for nearly all of the errors. The response body is now read before returning, including on error statuses.
2. **User ids containing `/` produce 404s.** The id was interpolated into the path unencoded. It is now encoded with `urlencoding::encode`, which is how other services already build gateway paths.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
