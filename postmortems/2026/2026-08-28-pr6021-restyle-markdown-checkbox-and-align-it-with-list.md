---
pr: 6021
title: "fix(editor): restyle markdown checkbox and align it with list bullets"
date: 2026-08-28
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/styles.css"
severity: user-facing
source: enriched
---

# fix(editor): restyle markdown checkbox and align it with list bullets

[#6021](https://github.com/macro-inc/macro/pull/6021), merged 2026-08-28.

## Symptom

Markdown checkboxes looked square and heavy and did not line up with list bullets.

## Root cause

The bullets and checkboxes used independent offsets in `LexicalMarkdown/styles.css`, and the checkbox used an outline that did not consistently follow rounded corners.

## Fix

Use a shared marker column for both types. Draw the checkbox with a 1.5-pixel border, rounded corners, a muted unchecked color, and a resized tick.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
