---
pr: 3866
title: "Fix keyboard shortcut escaping in blocks documentation"
date: 2026-06-09
area: "unknown"
crates: []
paths:
  - "docs/concepts/blocks.mdx"
severity: internal
source: enriched
---

# Fix keyboard shortcut escaping in blocks documentation

[#3866](https://github.com/macro-inc/macro/pull/3866), merged 2026-06-09.

## Symptom

The split creation shortcut in the blocks documentation displayed the backslash incorrectly.

## Root cause

The Markdown source in `docs/concepts/blocks.mdx` used a single backslash in the shortcut notation.

## Fix

Escape the backslash in the MDX source. The rendered shortcut can show a single literal backslash.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
