---
pr: 2918
title: "fix(call): improve mic noise suppression"
date: 2026-04-28
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
severity: user-facing
source: enriched
---

# fix(call): improve mic noise suppression

[#2918](https://github.com/macro-inc/macro/pull/2918), merged 2026-04-28.

## Symptom

Call users could hear muddy audio or lose microphone noise suppression when the Krisp processor was unavailable.

## Root cause

In `CallContext.tsx`, native capture processing was not consistently available as fallback, and track changes could leave stale or duplicate Krisp processors.

## Fix

Share microphone capture options across join, unmute, and device changes, and use native suppression and voice isolation as fallback. Await processor and track cleanup and use the medium Krisp quality setting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2553](https://github.com/macro-inc/macro/pull/2553): Earlier fix for preserving noise suppression across microphone changes.
