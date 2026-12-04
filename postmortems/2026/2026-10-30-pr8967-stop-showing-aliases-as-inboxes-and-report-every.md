---
pr: 8967
title: "fix(email): stop showing aliases as inboxes and report every inbox connection outcome"
date: 2026-10-30
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/email-compose/browser-test/sender-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sender.browser.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/ui-shim.ts"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/link-outcome.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(email): stop showing aliases as inboxes and report every inbox connection outcome

[#8967](https://github.com/macro-inc/macro/pull/8967), merged 2026-10-30.

## Symptom

The inbox selector could make a Gmail send-as alias look like a separate inbox. Connecting another account could finish silently.

## Root cause

`fromInboxOptions` flattened aliases into the entries counted as inboxes. A plain add could return an existing link ID without explaining that the selected account was already connected.

## Fix

`EmailInboxSelector.tsx` counts connected inboxes separately from aliases. The link flow remembers existing inboxes before consent and reports the resolved outcome in `EmailAuth.tsx` and `link-outcome.ts`.

## How it was found

A user reported an unexpected inbox entry and repeated connection attempts with no visible outcome.

## Prevention

`apps/web/src/features/auth/EmailAuth.test.tsx` covers link outcomes. `apps/web/src/features/email-compose/browser-test/sender.browser.e2e.ts` covers sender and inbox choices.

## Prior art

- [#7982](https://github.com/macro-inc/macro/pull/7982): added the alias-scoped mail filter that still uses the selector.
