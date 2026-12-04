---
pr: 2911
title: "fix[channel]: on mobile no select messages"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix[channel]: on mobile no select messages

[#2911](https://github.com/macro-inc/macro/pull/2911), merged 2026-04-27.

## Symptom

Selected messages showed an accent bar on touch devices.

## Root cause

The selected-message rule in `js/app/packages/app/index.css` applied without checking the touch-device marker.

## Fix

Scope the selected message accent bar rule to non-touch devices. That matches the guard on the neighboring highlighted-message rule.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
