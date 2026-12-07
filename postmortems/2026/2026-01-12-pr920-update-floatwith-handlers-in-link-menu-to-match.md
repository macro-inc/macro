---
pr: 920
title: "fix(md): update floatWith handlers in link menu to match mentions menu"
date: 2026-01-12
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
severity: user-facing
source: enriched
---

# fix(md): update floatWith handlers in link menu to match mentions menu

[#920](https://github.com/macro-inc/macro/pull/920), merged 2026-01-12.

## Symptom

_not recorded_

## Root cause

`FloatingLinkMenu` duplicated its popup across distinct branches for an existing link element and a text selection.

## Fix

Derive the element and selection positioning options separately in `FloatingLinkMenu.tsx`. Render a single popup that chooses its anchor from `linkInfo`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
