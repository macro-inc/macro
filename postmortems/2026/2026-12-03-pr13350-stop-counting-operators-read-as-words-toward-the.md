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
source: enriched
---

# fix(search): stop counting operators read as words toward the composer

[#13350](https://github.com/macro-inc/macro/pull/13350), merged 2026-12-03.

## Symptom

Command K and mobile Search could switch into the agent composer when the query consisted of search operators.

## Root cause

`universal-input-mode.ts` excluded only operators parsed as active filters or still being typed. Valid operator text treated as words could count toward the composer threshold.

## Fix

The mode check excludes recognized email search operators even when they are treated as words, and preserves a quoted value as one token. Unrecognized names still count as text.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/core/universal-input-mode.test.ts` covers operator-only input with operators treated as words.

## Prior art

- [#12747](https://github.com/macro-inc/macro/pull/12747): previously kept operator searches in the plain Command K field.
