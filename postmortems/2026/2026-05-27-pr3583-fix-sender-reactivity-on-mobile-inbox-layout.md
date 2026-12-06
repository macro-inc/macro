---
pr: 3583
title: "fix(soup): fix sender reactivity on mobile inbox layout"
date: 2026-05-27
area: "soup"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/narrow-inbox-layout.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix sender reactivity on mobile inbox layout

[#3583](https://github.com/macro-inc/macro/pull/3583), merged 2026-05-27.

## Symptom

The latest sender name could stay stale in the mobile inbox row.

## Root cause

In `narrow-inbox-layout.tsx`, `NarrowInboxLayout` selected the sender-name resource once during setup.

## Fix

Make the name lookup an accessor and call it when rendering `senderFirstName`. The displayed sender can follow changes to the latest message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
