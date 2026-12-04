---
pr: 4895
title: "fix(email): clearer divider between message and reply input"
date: 2026-07-15
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/MessageContainer.tsx"
severity: user-facing
source: backfilled
---

# fix(email): clearer divider between message and reply input

[#4895](https://github.com/macro-inc/macro/pull/4895), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the email thread view, the inline reply input bled into the received message above it — the divider between them used `border-edge-muted`, which is nearly invisible against the message card background, making it hard to tell where the received email ends and the reply starts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
