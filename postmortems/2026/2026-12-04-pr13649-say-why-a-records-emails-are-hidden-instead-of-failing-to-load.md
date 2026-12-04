---
pr: 13649
title: "fix(crm): say why a record's emails are hidden instead of failing to load"
date: 2026-12-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-mail.ts"
  - "apps/web/src/features/crm/views/recent-emails.tsx"
  - "apps/web/src/features/crm/views/contact-emails-section.tsx"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "apps/web/src/features/crm/core/contact.ts"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/archive/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/archive/picker-preview.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(crm): say why a record's emails are hidden instead of failing to load

[#13649](https://github.com/macro-inc/macro/pull/13649), opened 2026-12-04.

## Symptom

On an archived person's page, **Recent emails** and the **Emails** tab showed "Couldn't load this list." After **Restore** the person was live, but the error stayed until a reload. People restored with their company kept the error even after a reload.

## Root cause

The person's email lists asked for mail by the person's addresses whatever the record's state. The email service's CRM scope check refuses an address whose contact or company is archived, or whose company has email sync off. Soup turns a refused address into an error; it only leaves out threads for a refused domain (#9606). Restore didn't change the query's input, the addresses, so the errored result stayed under the same key. A company restore leaves email sync off, so its people's reads stayed refused.

## Fix

Each record kind's email lists share one rule (`views/record-mail.ts`): no read while the record is archived or its company's sync is off, and a note saying why. A live person's page reads its company for the sync setting, which the contact detail doesn't carry, before it reads the mail; an archived person's lists say so without waiting for that read. When the record is restored or sync turned on, the input gets its addresses back, the key changes, and the list reads in place. While the mail isn't read, the lists get an empty, disabled source: the GraphQL Soup list keeps a previous input's rows until the next input's page arrives, which a disabled read never does, so a list open during an archive would keep its threads.

## How it was found

Seen on dev while checking the archive and restore flow, on a throwaway person. A review of the first fix found the company-restore case, and the walk on the PR preview found the lists keeping their threads when archived in place.

## Prevention

The CRM archive browser harness now serves Recent emails and the Emails tab from a fake that refuses mail the way the server does. Like the real list, it keeps a previous input's rows. Its tests cover an archived person and company, a person restored in place, a person archived with each list open, a person under a company with sync off, and a person read without a company summary, on desktop and phone. Each fails without the fix.

## Prior art

- #9606 (fix(soup): omit email threads when the CRM domain scope is rejected): the server side of the same refusal, for company domains only.
- #9572 (feat(crm): unify archive and restore controls): added the archive and restore flow whose email lists this fixes.
