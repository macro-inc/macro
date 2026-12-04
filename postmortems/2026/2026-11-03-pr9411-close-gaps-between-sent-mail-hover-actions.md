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
source: backfilled
---

# fix(email): close gaps between sent-mail hover actions

[#9411](https://github.com/macro-inc/macro/pull/9411), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Sent-only email threads hide Unarchive, leaving a gap between the star and command-menu buttons because the hidden timestamp still reserves its width.

## Fix

- Remove the timestamp from layout while row actions are revealed by hover or keyboard focus.
- Document the trailing-action spacing behavior.

Before (isolated row components):



After:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
