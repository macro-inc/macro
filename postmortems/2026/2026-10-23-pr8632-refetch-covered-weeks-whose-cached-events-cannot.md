---
pr: 8632
title: "fix(calendar): refetch covered weeks whose cached events cannot be read"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): refetch covered weeks whose cached events cannot be read

[#8632](https://github.com/macro-inc/macro/pull/8632), merged 2026-10-23.

## Symptom

A calendar viewport could omit a one-off event already returned by the server and treat the covered week as loaded.

## Root cause

Older cache records lacked newly selected calendar fields, so their records could not be read even though week coverage still existed.

## Fix

In `queries/calendar/graphql/range.ts`, a covered range with unreadable occurrences can refetch once per affected week for that host. The response repairs the relevant cache records.

## How it was found

An isolated browser with older cached occurrences reproduced the empty covered weeks.

## Prevention

`queries/calendar/graphql/tests/range.test.ts` checks refetching a covered viewport with unreadable records.

## Prior art

None found.
