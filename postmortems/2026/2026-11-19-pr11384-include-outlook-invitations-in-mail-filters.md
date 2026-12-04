---
pr: 11384
title: "fix(email): include Outlook invitations in Mail filters"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/queries/use-focus-email-source.test.ts"
  - "apps/web/src/lib/queries/email/focus-mapping.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-list1-filters.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): include Outlook invitations in Mail filters

[#11384](https://github.com/macro-inc/macro/pull/11384), merged 2026-11-19.

## Symptom

Mail's Calendar invite filter omitted Outlook meeting requests delivered as calendar parts.

## Root cause

The server returned the calendar fact, but the row filter only saw the attachment-derived flag.

## Fix

Project the GraphQL calendar invitation aggregate into the shared row flag in the mail mapping. The same predicate now matches inline invitations.

## How it was found

_not recorded_

## Prevention

Cover Outlook invitations in `apps/web/tests/email-e2e/ways-list1-filters.spec.ts` and mapping in `focus-mapping.test.ts` and `use-focus-email-source.test.ts`.

## Prior art

None found.
