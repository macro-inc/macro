---
pr: 1159
title: "fix(md): make unfurl link data in floating menu reactive"
date: 2026-01-27
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
severity: user-facing
source: enriched
---

# fix(md): make unfurl link data in floating menu reactive

[#1159](https://github.com/macro-inc/macro/pull/1159), merged 2026-01-27.

## Symptom

The editor's floating link menu did not show a preview for the selected link.

## Root cause

`FloatingLinkMenu` passed the initial value of `linkInfo()?.url` to `useUnfurl` before
the current link was resolved.

## Fix

`js/app/packages/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx`
calls `useUnfurl` with the current URL inside its reactive preview calculation. Changes
to the selected link feed that URL into the preview lookup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
