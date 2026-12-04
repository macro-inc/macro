---
pr: 13360
title: "fix(search): show an address as text in Command K's Search for"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/core/input.test.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): show an address as text in Command K's Search for

[#13360](https://github.com/macro-inc/macro/pull/13360), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While extraction ran, a Command K search draft's Search for showed the composer's own Markdown, where a typed address is an `<m-link>` tag. The search field escapes every `@` it imports, so the tag's JSON stopped parsing: the page logged "Bad escaped character in JSON" on each keystroke and the field showed "Unknown Link" in place of the address. A draft's search query now holds the words the Markdown says, read the way the search field reads its own text, both for the text shown while extraction runs and for a query the model copies from it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/core/input.test.ts`

## Prior art

_not recorded_
