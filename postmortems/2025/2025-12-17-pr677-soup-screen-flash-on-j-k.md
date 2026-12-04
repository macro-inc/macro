---
pr: 677
title: "fix (soup): screen flash on j/k"
date: 2025-12-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ActiveTabAttachment.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/signal/tabAttachments.ts"
severity: user-facing
source: enriched
---

# fix (soup): screen flash on j/k

[#677](https://github.com/macro-inc/macro/pull/677), merged 2025-12-17.

## Symptom

The Soup screen flashed when navigating with J or K.

## Root cause

_not recorded_

## Fix

Remove `ActiveTabAttachment.tsx` and use `useTabAttachments` inside `useChatInput.tsx`. An effect now adds attachments for open tabs and removes attachments for tabs that close.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#624](https://github.com/macro-inc/macro/pull/624): It addressed automatic attachment of open tabs.
- [#666](https://github.com/macro-inc/macro/pull/666): It addressed automatic attachment for additional entity types.
