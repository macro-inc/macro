---
pr: 13350
title: "fix(search): stop counting operators read as words toward the composer"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/core/universal-input-mode.test.ts"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): stop counting operators read as words toward the composer

[#13350](https://github.com/macro-inc/macro/pull/13350), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Command K and phone Search switch to the agent composer once 34 characters of the field aren't search operators, but they left out only the operators the rest of the search applies, so beside `type:doc` two `from:` senders or a quoted `subject:` counted as a request and turned the search into a draft. Whole operators the search reads as words are now left out like ones still being typed, with a quoted value kept as one token; a name the search doesn't know, such as `form:`, still counts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/core/universal-input-mode.test.ts`

## Prior art

_not recorded_
