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
source: backfilled
---

# fix(calendar): prefill Email guests with the event title

[#8652](https://github.com/macro-inc/macro/pull/8652), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email guests opened the composer with the event's guests but an empty subject, while Forward by email and Google Calendar's own email-guests action fill in the event title. It now prefills the subject with the same title Forward by email uses, on desktop and in the phone's full-screen composer.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
