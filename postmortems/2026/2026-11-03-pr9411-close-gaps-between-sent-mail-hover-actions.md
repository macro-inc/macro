---
pr: 9411
title: "fix(email): close gaps between sent-mail hover actions"
date: 2026-11-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/composed/list-entity/row-end.tsx"
severity: user-facing
source: enriched
---

# fix(email): close gaps between sent-mail hover actions

[#9411](https://github.com/macro-inc/macro/pull/9411), merged 2026-11-03.

## Symptom

Sent-only email rows showed a gap between hover actions when Unarchive was absent.

## Root cause

The hidden timestamp still occupied layout space while the trailing actions were revealed.

## Fix

The shared entity row removes the timestamp from layout while hover or keyboard focus reveals its actions. The remaining actions sit together.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
