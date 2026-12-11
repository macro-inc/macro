---
pr: 878
title: "fix(crm): promise no restore when a hidden company already has a domain"
date: 2026-12-11
area: "crm"
crates: []
paths:
  - "apps/web/src/features/crm/views/company-domain-error.test.ts"
  - "apps/web/src/features/crm/views/company-domain-error.ts"
  - "apps/web/src/features/crm/views/company-domain-field.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr878-promise-no-restore-when-hidden-company-has-domain.md"
severity: internal
source: written
---

# fix(crm): promise no restore when a hidden company already has a domain

[#878](https://github.com/macro-inc/macro-internal/pull/878).

## Symptom

An admin adding a domain that a teammate's private company already has was told "An archived company already has this domain. A team admin can restore it or remove the domain from it." The admin can neither see nor restore that company. Private records can't be authored in production yet, so only internal dev testing reached it.

## Root cause

The server withholds the holder's name whenever the caller can't see it, and #839 made a teammate's private company answer exactly as an archived one does, so the refusal reveals nothing. The app's message for a withheld holder had been written when an archived company was the only case, and it promised a restore that only fits that case.

## Fix

The message for a withheld holder now says only that a company the person can't see already has the domain, which is true for both cases and offers nothing they can't do. The key is renamed from `companyDomainTakenArchived` to `companyDomainTakenHidden`.

## How it was found

The dev walk of the private-records rollout, as an admin adding a teammate's private company's domain.

## Prevention

`company-domain-error.test.ts` builds the refusal the way the GraphQL write error does, with and without the holder's name, and checks that a withheld name gets the message for a company the person can't see. The wording itself is not asserted, per the web testing rules.

## Prior art

- [#839](https://github.com/macro-inc/macro-internal/pull/839) made a private company's domain answer as an archived company's does, so that the refusal does not disclose a private record. It kept the archived wording, which then reached the private case.
- [#11937](https://github.com/macro-inc/macro/pull/11937) added domain editing and the archived-holder message.
