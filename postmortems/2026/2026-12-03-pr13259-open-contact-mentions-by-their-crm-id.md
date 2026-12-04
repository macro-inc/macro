---
pr: 13259
title: "fix(crm): open contact mentions by their CRM id"
date: 2026-12-03
area: "crm"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/mention-record.test.ts"
  - "apps/web/src/features/crm/mention-record.ts"
  - "apps/web/src/features/crm/queries/mention-lookup.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/nodes/ContactMentionNode.ts"
  - "packages/lexical-core/tests/contact-mention.test.ts"
severity: user-facing
source: enriched
---

# fix(crm): open contact mentions by their CRM id

[#13259](https://github.com/macro-inc/macro/pull/13259), merged 2026-12-03.

## Symptom

Contact mention chips could open an invalid contact route, and company chips could open the contact route. A company with no domain could also render without a label.

## Root cause

The mention path treated the chip's address as the contact route ID and used contact navigation for both record types.

## Fix

`crm/mention-record.ts` resolves the type and CRM ID for modern chips and looks up legacy chips by address or domain. The contact mention decorator opens the resolved record and preserves the company label.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/mention-record.test.ts`, the Lexical decorator `browser-test/contact-mention.browser.e2e.ts`, and `packages/lexical-core/tests/contact-mention.test.ts` cover resolution and rendering.

## Prior art

None found.
