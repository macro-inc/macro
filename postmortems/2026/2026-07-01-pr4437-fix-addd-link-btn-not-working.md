---
pr: 4437
title: "fix(md): fix addd link btn not working"
date: 2026-07-01
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix addd link btn not working

[#4437](https://github.com/macro-inc/macro/pull/4437), merged 2026-07-01.

## Symptom

The Markdown Add link button could fail to insert a link.

## Root cause

`$tryInsertLink` rejected the operation unless the editor root was the active DOM element, including when toolbar interaction moved focus.

## Fix

`js/app/packages/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts` removes that focus requirement. `Dropdown.tsx` also adds the menu shadow style.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
