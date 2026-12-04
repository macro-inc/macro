---
pr: 8804
title: "fix(email-compose): keep edits through lag, offline and cold starts"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/package.json"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/emptied-draft-delete.test.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/views/compose-focus.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-offline.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/lib/queries/email/queued-sends.test.ts"
  - "apps/web/src/lib/queries/email/queued-sends.ts"
  - "bun.lock"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/observability.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep edits through lag, offline and cold starts

[#8804](https://github.com/macro-inc/macro/pull/8804), merged 2026-10-30.

## Symptom

Slow or offline email drafting could lose recipients, hide offline save state, or steal focus. A cold composer could disable all fields, and a sent draft could briefly reappear in its thread.

## Root cause

Draft save and delete could overlap, deferred recipient focus could override a user's focus, and initial inbox and queued-send state were not shared promptly across the compose and thread paths.

## Fix

Make saves wait for an in-flight delete in `draft-persistence.ts` and surface local-only edits in `draft-sync-status.tsx`. Guard deferred recipient focus and keep the From row available while inboxes load. Refresh queued-send state after sending and trace sender changes in `draft-transfer.ts`.

## How it was found

_not recorded_

## Prevention

The PR body records regression coverage for the Gmail and Outlook compose paths and propagation of the sender-switch trace.

## Prior art

None found.
