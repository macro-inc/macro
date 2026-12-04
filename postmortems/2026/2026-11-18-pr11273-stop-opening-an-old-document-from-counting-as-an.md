---
pr: 11273
title: "fix(markdown): stop opening an old document from counting as an edit"
date: 2026-11-18
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.ts"
severity: user-facing
source: enriched
---

# fix(markdown): stop opening an old document from counting as an edit

[#11273](https://github.com/macro-inc/macro/pull/11273), merged 2026-11-18.

## Symptom

Opening an old Markdown document or task updated its timestamp and recorded an edit even when the viewer made no changes.

## Root cause

`documentMetadataPlugin` stamped `MARKDOWN_VERSION_COUNTER` in a follow-up update after node changes. Initialization could trigger that update after collaboration began syncing.

## Fix

`documentMetadataPlugin.ts` stamps the version in a root node transform as part of the update that needs it. Initialization and collaboration metadata no longer need the separate follow-up write.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.test.ts` covers metadata stamping and editor initialization.

## Prior art

None found.
