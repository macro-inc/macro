---
pr: 6681
title: "fix(calendar): group Home reminders by delivery time"
date: 2026-09-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/calendar-entity.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calendar): group Home reminders by delivery time

[#6681](https://github.com/macro-inc/macro/pull/6681), merged 2026-09-21.

## Symptom

An old calendar reminder could appear in Home's Last hour group after a recent metadata sync.

## Root cause

With server notification sorting off, GraphQL omitted `notified_at`, so the transformer fell back to the event's more recent metadata timestamp.

## Fix

Derive a fallback from the latest undeleted reminder delivery or the REST reminder-delivery field in `transform-utils.ts`. Preserve explicit notification timestamps and the existing precedence for newer live notifications and own activity.

## How it was found

The PR body records a reproduction using an older synthetic reminder and a recent metadata sync.

## Prevention

`calendar-entity.test.ts` covers reminder timestamp derivation and ordering precedence.

## Prior art

None found.
