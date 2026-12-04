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
source: backfilled
---

# fix(soup): ListEntities prompt is out of date

[#5066](https://github.com/macro-inc/macro/pull/5066), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ListEntities already supports filtering emails by created_at/updated_at (ca/ua) end-to-end in email_pg_repo, but the tool's ef schema description never documented it, so the AI had no way to know how to filter emails by a recent time window; documents ca/ua usage with a worked "last 7 days" example. Fixes MACRO-2543.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
