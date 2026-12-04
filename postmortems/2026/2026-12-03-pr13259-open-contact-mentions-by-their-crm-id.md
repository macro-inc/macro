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
source: backfilled
---

# fix(crm): open contact mentions by their CRM id

[#13259](https://github.com/macro-inc/macro/pull/13259), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Clicking a contact chip (`<m-contact-mention>`, the chip agents write for a CRM person or company) opened the person page with the chip's address in place of a record id, encoded twice, so every person chip landed on "This contact couldn't be loaded". Company chips went to the contact route too. A company chip whose company has no domain drew only its icon, and copied as empty text.

## Fix

A chip opens `{ type: 'contact' | 'company', id: contactId }`, the same split request a CRM document mention makes: a new split on desktop, in place on touch.

Chips written before contacts had CRM ids carry an address in `contactId`. Only those look the record up, by email (`/crm/contacts/by-email`) or by domain (`/crm/companies/by-domain`), and then open it:

```
click ─► contactId is a UUID? ── yes ─► open { type, id }
                │
                no ─► member has CRM access? ── no ─► toast: no CRM access
                         │
                         yes ─► lookup by email / a teammate
                                  ├─ found ─► open { type, id }
                                  ├─ none  ─► toast: isn't in your CRM
                                  └─ error ─► toast: couldn't open
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/mention-record.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.tsx`
- `packages/lexical-core/tests/contact-mention.test.ts`

## Prior art

_not recorded_
