---
pr: 8331
title: "fix(block-md): update document title live when another person changes it"
date: 2026-10-21
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
severity: user-facing
source: backfilled
---

# fix(block-md): update document title live when another person changes it

[#8331](https://github.com/macro-inc/macro/pull/8331), merged 2026-10-21.

## Symptom

In `MarkdownDetail.tsx`, the `persistedName` was coming from static metadata loaded when the document was first opened (`props.data.metadata.documentName`). When another user renamed the document, this static value wouldn't update.

## Root cause

_not recorded_

## Fix

Fixes the bug where markdown document titles don't update live when another person changes them, requiring a page refresh to see the updated title.

## How it was found

_not recorded_

## Prevention

- TypeScript check passes
- Lint passes
- Existing `FileDetail.test.tsx` tests pass
- Manual verification: app loads, documents display titles correctly

[Document title display working](https://cursor.com/agents/bc-9bc91921-e68f-46f9-8caf-652b65f408e0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fscreenshots%2Fdocument-title-demo.webp)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-9bc91921-e68f-46f9-8caf-652b65f408e0?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9bc91921-e68f-46f9-8caf-652b65f408e0&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
