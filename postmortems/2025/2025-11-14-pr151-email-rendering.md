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
source: enriched
---

# fix: email rendering

[#151](https://github.com/macro-inc/macro/pull/151), merged 2025-11-14.

## Symptom

Email color processing failed in the minified build, and email drafts containing tables had serialization problems.

## Root cause

`processEmailColors` parsed theme colors from CSS, and `HtmlRenderNode` exported embedded email HTML directly as children of a regular `div`.

## Fix

`transformEmailColors.ts` reads theme channels from `themeReactive`, and `EmailMessageBody.tsx` invokes color processing with `untrack`. `HtmlRender.tsx` mounts email HTML in an open shadow root. `HtmlRenderNode` exports the HTML inside a declarative shadow DOM template and imports the template contents back into the node.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
