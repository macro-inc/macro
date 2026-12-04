---
pr: 2171
title: "fix(ai): handle stream errors"
date: 2026-03-25
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/message/ChatMessages.tsx"
  - "js/app/packages/core/component/AI/util/handleError.ts"
severity: user-facing
source: enriched
---

# fix(ai): handle stream errors

[#2171](https://github.com/macro-inc/macro/pull/2171), merged 2026-03-25.

## Symptom

A failed chat stream could end without a useful error toast.

## Root cause

`ChatMessages.tsx` did not react to the latest stream item's error state. The separate `handleError.ts` helper only offered a generic message.

## Fix

`ChatMessages.tsx` checks new stream data for an error and displays available error details or a generic failure message. The standalone handler is removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
