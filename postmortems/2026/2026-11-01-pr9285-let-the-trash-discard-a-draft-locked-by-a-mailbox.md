---
pr: 9285
title: "fix(email-compose): let the trash discard a draft locked by a mailbox conflict"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/draft-action-hotkeys.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-message/core/message-operation.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): let the trash discard a draft locked by a mailbox conflict

[#9285](https://github.com/macro-inc/macro/pull/9285), merged 2026-11-01.

## Symptom

The trash icon and discard shortcut did nothing in the new-email composer when a draft
was locked by a mailbox conflict or an unconfirmed attachment write.

## Root cause

The composer used the editing and persistence gate for discard, even for draft operation
states the server could delete.

## Fix

`apps/web/src/features/email-message/core/message-operation.ts` adds
`operationBlocksDiscard`. The new-email composer, toolbar, and hotkeys use the separate
discard gate while retaining edit restrictions and blocking discard during unresolved
delivery.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/compose-persistence.test.ts` checks
discard for draft conflicts and unconfirmed attachment writes alongside blocked delivery
states.

## Prior art

None found.
