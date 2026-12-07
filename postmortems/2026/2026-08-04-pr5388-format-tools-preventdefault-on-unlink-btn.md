---
pr: 5388
title: "fix(md): format-tools - preventDefault on unlink btn"
date: 2026-08-04
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/FormatTools.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingFormatMenu.tsx"
severity: user-facing
source: enriched
---

# fix(md): format-tools - preventDefault on unlink btn

[#5388](https://github.com/macro-inc/macro/pull/5388), merged 2026-08-04.

## Symptom

Using the link or unlink controls could disturb the markdown selection when the control
received pointer focus.

## Root cause

The toolbar buttons let pointer-down run its default focus behavior. The link handler
also let its event propagate.

## Fix

`apps/web/src/features/block-md/component/FormatTools.tsx` prevents default pointer-down
behavior for the affected controls. Its link handler and the one in
`FloatingFormatMenu.tsx` prevent default behavior and stop propagation when given an
event.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
