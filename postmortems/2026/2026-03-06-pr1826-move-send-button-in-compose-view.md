---
pr: 1826
title: "fix(email): Move send button in compose view"
date: 2026-03-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Move send button in compose view

[#1826](https://github.com/macro-inc/macro/pull/1826), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `block-email/component/ComposeEmailInput.tsx`, the send button moves out of its previous wrapper into a new position in the compose controls. The button uses a circular arrow treatment and preserves the submitting and disabled checks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
