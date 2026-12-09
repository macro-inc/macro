---
pr: 7295
title: "fix(web): show bot sender names in Home reply notifications"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
severity: user-facing
source: enriched
---

# fix(web): show bot sender names in Home reply notifications

[#7295](https://github.com/macro-inc/macro/pull/7295), merged 2026-10-01.

## Symptom

A bot reply notification in Home could display the thread author's name while opening
the bot's reply.

## Root cause

 `HomeListEntity` used reply metadata only when it had a human sender ID. Without one,
it fell back to the root message sender.

## Fix

`apps/web/src/features/home/components/HomeListEntity.tsx` reads the notification's
display name when the reply lacks a sender ID. An absent or blank name uses the generic
sender label.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/home/components/home-press.test.tsx` covers a human-to-bot sender
change and missing-name fallbacks.

## Prior art

None found.
