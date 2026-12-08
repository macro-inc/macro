---
pr: 8652
title: "fix(calendar): prefill Email guests with the event title"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/use-open-event-email.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): prefill Email guests with the event title

[#8652](https://github.com/macro-inc/macro/pull/8652), merged 2026-10-23.

## Symptom

Calendar's Email guests action opened a composer with recipients but an empty subject.

## Root cause

`use-open-event-email.ts` passed the guest list without an event title.

## Fix

The compose action sets its subject with `eventDisplayTitle`, the same title used for forwarding by email. Both desktop and mobile compose surfaces receive it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8562](https://github.com/macro-inc/macro/pull/8562): changed how Email guests opens its composer.
