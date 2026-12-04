---
pr: 9928
title: "fix(email-compose): judge a sent draft by the copy its send carried"
date: 2026-11-06
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/src/lib/queries/email/email-send-journal.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): judge a sent draft by the copy its send carried

[#9928](https://github.com/macro-inc/macro/pull/9928), merged 2026-11-06.

## Symptom

A draft sent in one browser tab could reappear in another as a duplicate, or edits could be judged against the wrong version.

## Root cause

The composer inferred delivered content from save acknowledgments and retained stale edit counters after restoring a draft.

## Fix

The send journal records the generation and revision actually sent. `draft-persistence.ts` compares local edits with that working copy and resets its baseline on restore, so it retains edits the send did not carry.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts` covers sent, refused, and restored edits. `apps/web/src/lib/queries/email/local-draft-store.test.ts` covers recording the sent copy.

## Prior art

- [#9623](https://github.com/macro-inc/macro/pull/9623): used server save acknowledgments to decide which edits a sent draft had carried.
