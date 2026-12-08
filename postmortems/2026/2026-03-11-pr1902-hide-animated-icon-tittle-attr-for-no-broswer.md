---
pr: 1902
title: "fix(icons): hide animated icon tittle attr for no broswer tooltip"
date: 2026-03-11
area: "icons"
crates: []
paths:
  - "js/app/packages/macro-icons/wide/animating/channel.tsx"
  - "js/app/packages/macro-icons/wide/animating/chat.tsx"
  - "js/app/packages/macro-icons/wide/animating/diagram.tsx"
  - "js/app/packages/macro-icons/wide/animating/email.tsx"
  - "js/app/packages/macro-icons/wide/animating/fileCode.tsx"
  - "js/app/packages/macro-icons/wide/animating/fileMd.tsx"
  - "js/app/packages/macro-icons/wide/animating/folder.tsx"
  - "js/app/packages/macro-icons/wide/animating/inbox.tsx"
  - "js/app/packages/macro-icons/wide/animating/noise.tsx"
  - "js/app/packages/macro-icons/wide/animating/plus.tsx"
  - "js/app/packages/macro-icons/wide/animating/preview.tsx"
  - "js/app/packages/macro-icons/wide/animating/profile.tsx"
  - "js/app/packages/macro-icons/wide/animating/search.tsx"
  - "js/app/packages/macro-icons/wide/animating/share.tsx"
  - "js/app/packages/macro-icons/wide/animating/sidebar.tsx"
  - "js/app/packages/macro-icons/wide/animating/signal.tsx"
  - "js/app/packages/macro-icons/wide/animating/sliders-horizontal.tsx"
  - "js/app/packages/macro-icons/wide/animating/sliders.tsx"
  - "js/app/packages/macro-icons/wide/animating/sort.tsx"
  - "js/app/packages/macro-icons/wide/animating/star.tsx"
  - "js/app/packages/macro-icons/wide/animating/task.tsx"
severity: user-facing
source: enriched
---

# fix(icons): hide animated icon tittle attr for no broswer tooltip

[#1902](https://github.com/macro-inc/macro/pull/1902), merged 2026-03-11.

## Symptom

Hovering an animated icon could show a browser tooltip.

## Root cause

The animated SVG components in `macro-icons/wide/animating` included SVG `title` elements that the browser surfaced on hover.

## Fix

The patch removes those elements from the rendered SVGs. This suppresses the browser-generated icon tooltips.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
