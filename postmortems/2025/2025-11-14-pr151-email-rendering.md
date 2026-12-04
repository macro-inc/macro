---
pr: 151
title: "fix: email rendering"
date: 2025-11-14
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/util/transformEmailColors.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/HtmlRender.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/lexical-core/nodes/HtmlRenderNode.ts"
severity: user-facing
source: backfilled
---

# fix: email rendering

[#151](https://github.com/macro-inc/macro/pull/151), merged 2025-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

1. Fixed email color processing issues. My naive oklch parsing was failing in the minified build. Now it uses our theme object. This should fix a big category of email rendering issues.
2. Issue with serializing emails with tables in drafts fixed by shoving them in shadow dom.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
