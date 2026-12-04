---
pr: 3878
title: "fix(soup): notifications unrolled for email"
date: 2026-06-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): notifications unrolled for email

[#3878](https://github.com/macro-inc/macro/pull/3878), merged 2026-06-09.

## Symptom

Email notifications appeared unrolled in the unified list.

## Root cause

The corrected `toNotificationEntity` mapping matched emails to notifications, and the unroll condition in `SoupViewList` did not exclude email rows.

## Fix

`soup-view.tsx` excludes email from the notification unroll condition. Email rows keep their ordinary rendering even when a notification now matches them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3792](https://github.com/macro-inc/macro/pull/3792): The corrected email notification mapping exposed the row rendering issue.
