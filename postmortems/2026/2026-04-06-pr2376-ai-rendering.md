---
pr: 2376
title: "fix ai rendering"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/message/AssistantMessage.tsx"
severity: user-facing
source: enriched
---

# fix ai rendering

[#2376](https://github.com/macro-inc/macro/pull/2376), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

`AssistantMessageParts` captured the current part as a value instead of retaining a reactive read of `part()`.

## Fix

In `AssistantMessage.tsx`, read the current part through an accessor. The tool-call, response, and text branches now dereference the part through that accessor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
