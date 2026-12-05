---
pr: 2741
title: "fix(md): fix busted portal scoping in email base input"
date: 2026-04-21
area: "md"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix busted portal scoping in email base input

[#2741](https://github.com/macro-inc/macro/pull/2741), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

The editor in `block-email/component/BaseInput.tsx` used the local portal scope.

## Fix

The editor now sets `portalScope` to `split`. Its portals use the containing split's scope.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
