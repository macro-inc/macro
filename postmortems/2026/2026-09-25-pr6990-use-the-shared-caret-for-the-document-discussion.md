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
source: enriched
---

# fix(comments): use the shared caret for the document Discussion toggle

[#6990](https://github.com/macro-inc/macro/pull/6990), merged 2026-09-25.

## Symptom

The Discussion disclosure on Markdown documents could look like a bullet.

## Root cause

`DocumentConversation.tsx` rendered Unicode triangles as text for its expanded and collapsed states.

## Fix

The control renders `CaretDown` or `CaretRight` at `size-3`. It uses the same caret treatment as CRM discussion.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/messages/DocumentConversation.test.tsx` verifies that the disclosure renders an icon.

## Prior art

- [#6628](https://github.com/macro-inc/macro/pull/6628): Updated the document discussion controls.
