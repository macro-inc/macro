---
pr: 220
title: "fix(soup): fix multiline code prev in soup"
date: 2025-11-18
area: "soup"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/styles.css"
  - "js/app/packages/core/component/LexicalMarkdown/theme.ts"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix multiline code prev in soup

[#220](https://github.com/macro-inc/macro/pull/220), merged 2025-11-18.

## Symptom

Multiline code rendered poorly in Soup message previews.

## Root cause

The last-message preview in `EntityWithEverything.tsx` allowed multiple lines, and `styles.css` applied a negative accessory offset to all static code boxes, including those without accessories.

## Fix

The row renders last-message markdown in single-line mode and vertically centers preview content. The list theme in `theme.ts` tightens code padding, and `styles.css` limits the negative offset to code boxes with accessories.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
