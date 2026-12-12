---
pr: 1231
title: "fix(macrod): keep polling a pairing through network blips and 5xx answers"
date: 2026-12-12
area: "macrod"
crates:
  - "macrod_cli"
paths:
  - "crates/ai/macrod/cli/src/clients/pairing.rs"
  - "crates/ai/macrod/cli/src/service.rs"
  - "crates/ai/macrod/cli/src/service/test.rs"
  - "crates/ai/macrod/cli/src/tui/app.rs"
  - "crates/ai/macrod/cli/src/enroll.rs"
  - "crates/ai/macrod/cli/src/mcp_server/lifecycle.rs"
severity: user-facing
source: written
---

# fix(macrod): keep polling a pairing through network blips and 5xx answers

[#1231](https://github.com/macro-inc/macro-internal/pull/1231).

## Symptom

While a user was approving a pairing code, one dropped connection, laptop
sleep or 502/503 during a deploy ended `macrod service` with "could not reach
the service to poll the pairing". The code the user was typing died with it,
and the desktop app restarted with a new one. The panel's pairing failed the
same way.

## Root cause

`pair()` awaited `PairingClient::claim(...)?`, and `claim` returned an error
for a send failure and for every status other than 202, 200 and 410, so a
transient failure was treated like a refusal.

## Fix

`claim` reports transport errors, 5xx and 429 as `ClaimStatus::Unavailable`.
The service's `wait_for_claim` keeps polling on it, backing off (jittered) up
to 10 seconds, until the code expires; Gone and other 4xx still end it. The
panel keeps polling too; enrollment and the MCP background claim already
retried and handle the new variant the same way.

## How it was found

Code reading of the pairing loop.

## Prevention

`service/test.rs` drives `wait_for_claim` against wiremock: a 503 then
Claimed pairs, a 403 ends it, an unreachable service is `Unavailable`, and
unanswered polls still stop at expiry. The new variant makes every claim
caller decide what a transient failure means.

## Prior art

- macro-inc/macro#11549: the daemon keeps its stream on transient refresh failures instead of dropping it; the same lesson for the pairing poll.
