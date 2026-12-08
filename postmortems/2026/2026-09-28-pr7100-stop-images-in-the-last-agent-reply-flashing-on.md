---
pr: 7100
title: "fix(agents): stop images in the last agent reply flashing on send"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/TextPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
severity: user-facing
source: enriched
---

# fix(agents): stop images in the last agent reply flashing on send

[#7100](https://github.com/macro-inc/macro/pull/7100), merged 2026-09-28.

## Symptom

Sending a new prompt made images in the previous agent reply flash and reload.

## Root cause

In `TextPart.tsx`, the previous reply briefly changed in-flight state. Its Markdown accessor retriggered the renderer even when the string stayed the same.

## Fix

Memoize that string in `apps/web/src/features/block-agent/component/parts/TextPart.tsx`. An in-flight change that preserves the text no longer rebuilds the image elements.

## How it was found

A local browser reproduction used a mutation observer to count image DOM recreations.

## Prevention

Add settled-message rerender coverage in `apps/web/src/features/block-agent/component/parts/TextPart.test.tsx`.

## Prior art

- [#6533](https://github.com/macro-inc/macro/pull/6533): addressed flashing inline content during AI response updates.
