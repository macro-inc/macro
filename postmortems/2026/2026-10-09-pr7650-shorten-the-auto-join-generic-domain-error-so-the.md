---
pr: 7650
title: "fix(teams): shorten the auto-join generic domain error so the toast fits"
date: 2026-10-09
area: "teams"
crates:
  - "teams"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(teams): shorten the auto-join generic domain error so the toast fits

[#7650](https://github.com/macro-inc/macro/pull/7650), merged 2026-10-09.

## Symptom

The Team settings toast cut off the error for auto-join on a generic email domain.

## Root cause

The client displayed the backend's full `GenericDomainNotAllowed` message in a fixed-width, single-line toast title.

## Fix

Shorten the backend error in `teams/src/domain/model.rs` and match its wording in the frontend fallback. Keep the domain in the server message.

## How it was found

_not recorded_

## Prevention

Assert the exact bad-request body in `crates/teams/src/inbound/axum_router/test.rs`.

## Prior art

None found.
