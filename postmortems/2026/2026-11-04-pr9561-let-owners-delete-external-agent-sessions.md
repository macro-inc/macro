---
pr: 9561
title: "fix(agents): let owners delete external agent sessions"
date: 2026-11-04
area: "agents"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/outbound/routing.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): let owners delete external agent sessions

[#9561](https://github.com/macro-inc/macro/pull/9561), merged 2026-11-04.

## Symptom

Deleting an externally hosted agent session returned “container unavailable” and left the session in the list.

## Root cause

`routing.rs` rejected teardown for an external runtime before the delete path removed its session row.

## Fix

Teardown returns success for this runtime kind without contacting a container provider. The delete operation can then remove the session row.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/outbound/routing/test.rs` adds external-session teardown coverage.

## Prior art

None found.
