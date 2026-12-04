---
pr: 8790
title: "fix(editor): finish uploads for images moved or copied mid-upload"
date: 2026-10-30
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/pasted-inline-image.test.ts"
  - "apps/web/src/features/email-compose/views/compose-toolbar-image.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(editor): finish uploads for images moved or copied mid-upload

[#8790](https://github.com/macro-inc/macro/pull/8790), merged 2026-10-30.

## Symptom

Email compose could still block send on a pasted image after its upload finished, particularly after moving or copying the image.

## Root cause

The Lexical media plugin associated the upload with the originating editor and node key, so a replacement node kept its local preview URL.

## Fix

Track pending uploads by preview URL in `mediaPlugin.ts` and bind matching nodes when they appear. Notify all bound nodes of completion or failure and add an inline image action to the compose toolbar.

## How it was found

QA found that a pasted Outlook inline image could not be sent.

## Prevention

Cover upload rebinding in `mediaPlugin.test.ts` and email behavior in `pasted-inline-image.test.ts` and `compose-toolbar-image.test.tsx`.

## Prior art

None found.
