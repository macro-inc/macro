---
pr: 13303
title: "fix(crm): open a tapped contact mention without its hover card"
date: 2026-12-03
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/concepts/mentions.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(crm): open a tapped contact mention without its hover card

[#13303](https://github.com/macro-inc/macro/pull/13303), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A finger's tap on a contact or company mention chip also fired its mouseenter, so the chip's desktop hover card opened along with the record. When the tap opened nothing (an address no CRM record has), the card stayed over the page. This happened on phones and on touchscreen laptops. The card now opens from pointer events and ignores a touch pointer, as the hover card for user mentions does. Its "Click to view … details" line also comes from the CRM locale now, where it was hardcoded English.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts`

## Prior art

_not recorded_
