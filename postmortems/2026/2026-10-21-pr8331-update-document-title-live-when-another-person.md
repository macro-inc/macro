---
pr: 8331
title: "fix(block-md): update document title live when another person changes it"
date: 2026-10-21
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
severity: user-facing
source: enriched
---

# fix(block-md): update document title live when another person changes it

[#8331](https://github.com/macro-inc/macro/pull/8331), merged 2026-10-21.

## Symptom

An open Markdown document did not show a title changed by a collaborator until refresh.

## Root cause

`MarkdownDetailContent` used only the initial metadata for `persistedName`.

## Fix

Subscribe to `useItemRawName` for the current document in `MarkdownDetail.tsx`. Prefer the live value and fall back to the initial metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
