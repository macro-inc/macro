---
pr: 5041
title: "fix(email): keep messages with draft replies expanded in thread view"
date: 2026-07-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(email): keep messages with draft replies expanded in thread view

[#5041](https://github.com/macro-inc/macro/pull/5041), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the email thread view, a draft reply renders inline inside the message it replies to — but only while that message is expanded. If you started a draft on a message and then a newer message arrived, the drafted-on message collapsed (it was no longer the last/unread message) and the draft vanished from view.

Messages with an in-progress draft reply now always stay expanded, matching Gmail and Superhuman behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
