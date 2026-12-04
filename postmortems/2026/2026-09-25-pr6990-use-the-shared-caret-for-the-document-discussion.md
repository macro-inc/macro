---
pr: 6990
title: "fix(comments): use the shared caret for the document Discussion toggle"
date: 2026-09-25
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
severity: user-facing
source: backfilled
---

# fix(comments): use the shared caret for the document Discussion toggle

[#6990](https://github.com/macro-inc/macro/pull/6990), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The collapse control on a markdown document's Discussion rendered the Unicode triangles `▾`/`▸` as text, which read as a bullet rather than a caret. It now uses the same Phosphor `CaretDown`/`CaretRight` icons at `size-3` that the CRM discussion already uses, so the two surfaces match.

Made with [Cursor](https://cursor.com)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/messages/DocumentConversation.test.tsx`

## Prior art

_not recorded_
