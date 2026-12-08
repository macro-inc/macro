---
pr: 6939
title: "fix(email): email inbox selector"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/tests/composer.ts"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/compose-email.ts"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/inbox-selection.test.ts"
  - "apps/web/src/features/email-view/inbox-selection.ts"
  - "apps/web/src/features/email-view/persistence.ts"
  - "apps/web/src/features/email-view/primitives/inbox-selection-reconciliation.test.ts"
  - "apps/web/src/features/email-view/primitives/inbox-selection-reconciliation.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): email inbox selector

[#6939](https://github.com/macro-inc/macro/pull/6939), merged 2026-09-25.

## Symptom

The active email inbox was unclear, and New email could start with a different sender.

## Root cause

The composer route did not pass an initial inbox ID, and the selector could retain multiple stored selections.

## Fix

Pass `initialInboxId` through `componentRegistry.tsx` to `EmailCompose` and initialize new mail from the selected account. Update `EmailInboxSelector.tsx`, `EmailSidebar.tsx`, and `EmailHeader.tsx` to show one active inbox or All inboxes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
