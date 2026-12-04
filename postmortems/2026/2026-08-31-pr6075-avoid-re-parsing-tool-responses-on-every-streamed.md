---
pr: 6075
title: "fix(web): avoid re-parsing tool responses on every streamed character"
date: 2026-08-31
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/tool/handler.tsx"
severity: user-facing
source: enriched
---

# fix(web): avoid re-parsing tool responses on every streamed character

[#6075](https://github.com/macro-inc/macro/pull/6075), merged 2026-08-31.

## Symptom

AI messages with completed tool calls could stream slowly.

## Root cause

`RenderTool` reparsed the Zod payload for each read as streamed tokens rebuilt the surrounding response object.

## Fix

`handler.tsx` memoizes the response input by tool ID, JSON payload identity, and name. Deserialization is memoized against that input, so token updates with the same payload skip the parse.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
