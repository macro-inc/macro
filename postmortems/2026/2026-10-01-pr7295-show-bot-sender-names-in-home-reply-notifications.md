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
source: backfilled
---

# fix(web): show bot sender names in Home reply notifications

[#7295](https://github.com/macro-inc/macro/pull/7295), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Home could label a bot reply notification with the thread author's name while clicking the row opened the bot's reply. Bot notifications have no human sender ID, so the label incorrectly fell back to the root message author.

Use the reply notification's `senderDisplayName` when no human sender ID is present. The reported row now reads “Codex in #bug-reports.” Unnamed senders display “Someone”; human names and “You” remain supported.

Validation:
- 11 tests pass in `home-press.test.tsx`, including reactive human-to-bot label updates and fallback cases.
- Chromium component fixture verifies labels and single activation on click.
- `just check` passes.
- Web TypeScript check passes with a 12 GB Node heap.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-press.test.tsx`

## Prior art

_not recorded_
