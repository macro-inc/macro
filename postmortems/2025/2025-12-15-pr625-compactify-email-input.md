---
pr: 625
title: "fix: compactify email input"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix: compactify email input

[#625](https://github.com/macro-inc/macro/pull/625), merged 2025-12-15.

## Symptom

The email composer reserved vertical space even when the message body was short.

## Root cause

`BaseInput.tsx` gave the body editor a fixed minimum height and separate vertical padding.

## Fix

Remove the minimum height and vertical padding from the editor while keeping its maximum height and scrolling. Let the recipient row wrap and adjust spacing around the reply selector, text input, and attachments.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
