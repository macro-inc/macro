---
pr: 1317
title: "fix(md): bump lexical version, add agents.md note"
date: 2026-02-04
area: "md"
crates: []
paths:
  - "js/app/AGENTS.md"
  - "js/app/packages/core/component/LexicalMarkdown/version.ts"
severity: user-facing
source: enriched
---

# fix(md): bump lexical version, add agents.md note

[#1317](https://github.com/macro-inc/macro/pull/1317), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`LexicalMarkdown/version.ts` increments `MARKDOWN_VERSION_COUNTER` to 1.2 for the theme mention node. The version history records that node addition.

## How it was found

_not recorded_

## Prevention

`js/app/AGENTS.md` requires incrementing the version counter when adding a Lexical node or making a breaking change to one.

## Prior art

None found.
