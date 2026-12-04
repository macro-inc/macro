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
source: enriched
---

# fix(crm): open a tapped contact mention without its hover card

[#13303](https://github.com/macro-inc/macro/pull/13303), merged 2026-12-03.

## Symptom

Tapping a contact or company mention on a touch screen could open its desktop hover
card, sometimes leaving it over the page when no record opened.

## Root cause

 `ContactMention` opened its card on mouse enter, including mouse events synthesized
from a touch tap.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx`
uses pointer events and ignores touch pointers for hover. The detail hint comes from the
CRM translations.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts`
checks that touch taps do not show the hover card.

## Prior art

- [#13259](https://github.com/macro-inc/macro/pull/13259): Changes how CRM mention taps resolve and open records.
