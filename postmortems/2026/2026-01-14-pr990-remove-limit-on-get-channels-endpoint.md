---
pr: 990
title: "fix(comms): remove limit on get_channels endpoint"
date: 2026-01-14
area: "comms"
crates: []
paths:
  - "rust/cloud-storage/comms/src/domain/models.rs"
  - "rust/cloud-storage/comms/src/outbound/postgres/comms_repo/dynamic.rs"
severity: user-facing
source: enriched
---

# fix(comms): remove limit on get_channels endpoint

[#990](https://github.com/macro-inc/macro/pull/990), merged 2026-01-14.

## Symptom

Calls to the channels endpoint without a limit returned at most 20 channels.

## Root cause

The request conversion in `comms/src/domain/models.rs` defaulted missing limits to 20 and clamped supplied limits to 20–100.

## Fix

Keep the limit optional when converting `GetChannelsRequest` to `GetChannelsParams`. Pass the optional value to the PostgreSQL path in `comms_repo/dynamic.rs` so an omitted limit remains unset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
