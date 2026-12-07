---
pr: 9294
title: "fix(connection-gateway): stop paging on stalled clients the gateway drops on purpose"
date: 2026-11-01
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: enriched
---

# fix(connection-gateway): stop paging on stalled clients the gateway drops on purpose

[#9294](https://github.com/macro-inc/macro/pull/9294), merged 2026-11-01.

## Symptom

The production gateway queue consumer monitor paged when the service dropped clients that stopped reading their websockets.

## Root cause

A full per-connection outbound queue was reported as a failed Redis dispatch even though dropping that client was expected.

## Fix

`connection.rs` returns `SendOutcome::Dropped` for stalled connections. `sender.rs` records the drop separately from a consumer error.

## How it was found

The PR body reports that stalled client drops accounted for nearly all sampled monitor errors.

## Prevention

`connection/test.rs` asserts the drop outcome for the connection case.

## Prior art

- [#6385](https://github.com/macro-inc/macro/pull/6385): Introduced the behavior that drops clients whose websocket stops draining.
