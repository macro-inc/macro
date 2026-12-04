---
pr: 5065
title: "fix(dynamic-ui): render emails correctly in AI list widgets"
date: 2026-07-22
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
severity: user-facing
source: backfilled
---

# fix(dynamic-ui): render emails correctly in AI list widgets

[#5065](https://github.com/macro-inc/macro/pull/5065), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the dynamic-UI `list` widget to map the `email` entity type to its soup id filter (previously only `email_thread` was mapped, so AI-rendered email list items were silently dropped) and wires up click-to-open on list rows for all entity types, including email (task 2542).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
