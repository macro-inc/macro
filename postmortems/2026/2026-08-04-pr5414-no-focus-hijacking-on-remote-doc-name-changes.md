---
pr: 5414
title: "fix(md): no focus hijacking on remote doc name changes"
date: 2026-08-04
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/TagMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): no focus hijacking on remote doc name changes

[#5414](https://github.com/macro-inc/macro/pull/5414), merged 2026-08-04.

## Symptom

A remote document rename could pull focus or scroll the editor.

## Root cause

Lexical mention decorators applied remote label updates as discrete historic transactions without selection and scrolling suppression tags.

## Fix

`PullRequestMention.tsx`, `TagMention.tsx`, and the affected mention decorators include `SKIP_DOM_SELECTION_TAG` and `SKIP_SCROLL_INTO_VIEW_TAG` on those updates. The label can refresh without moving the editor selection or scrolling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
