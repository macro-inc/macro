---
pr: 1426
title: "fix(lexical-core): make unknown-mention regex specific to <m-tags> not just <tags>"
date: 2026-02-09
area: "lexical-core"
crates: []
paths:
  - "js/app/packages/lexical-core/transformers/unknownMention.ts"
severity: user-facing
source: enriched
---

# fix(lexical-core): make unknown-mention regex specific to <m-tags> not just <tags>

[#1426](https://github.com/macro-inc/macro/pull/1426), merged 2026-02-09.

## Symptom

Plain XML-like tags could be parsed as unknown mentions instead of displayed as text.

## Root cause

Both expressions in `UNKNOWN_MENTION` accepted arbitrary alphanumeric tag names.

## Fix

`unknownMention.ts` requires the `m-` prefix in both the live and import patterns. Unprefixed tags remain ordinary text.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
