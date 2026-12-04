---
pr: 5066
title: "fix(soup): ListEntities prompt is out of date"
date: 2026-07-22
area: "soup"
crates:
  - "soup"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/soup/src/inbound/toolset/list_entities.rs"
  - "crates/soup/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): ListEntities prompt is out of date

[#5066](https://github.com/macro-inc/macro/pull/5066), merged 2026-07-22.

## Symptom

The AI could miss how to request emails from a recent time window with `ListEntities`.

## Root cause

The `ef` schema description in `crates/soup/src/inbound/toolset/list_entities.rs` omitted the implemented created-at and updated-at filters.

## Fix

Document the `ca` and `ua` email filter keys and give a seven-day example. The tool schema now exposes that time-range capability to callers.

## How it was found

_not recorded_

## Prevention

`crates/soup/src/inbound/toolset/test.rs` checks the generated schema and deserializes an email updated-at range.

## Prior art

None found.
