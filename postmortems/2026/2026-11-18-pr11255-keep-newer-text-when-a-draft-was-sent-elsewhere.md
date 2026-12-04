---
pr: 11255
title: "fix(email): keep newer text when a draft was sent elsewhere"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-server.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-send2-kept.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep newer text when a draft was sent elsewhere

[#11255](https://github.com/macro-inc/macro/pull/11255), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When another device sent a draft (or its schedule went out) while this composer was open, text typed here afterwards was lost without a word. The composer saved that text into the sent draft, and the server refused the save with `DRAFT_ALREADY_SENT`. On that refusal the composer reset itself, which cleared the editor. The reset also changed the composer's identity version, which silenced the "This scheduled email was sent" notice the failed save would otherwise have shown.

The composer did not keep the text when it read the draft as sent either. While this device's copy of the draft is queued for the server, the composer ignores that read. The refusal of the queued save was the only signal it acted on.

On main, the browser test whose save is refused fails at its notice in every run (45 of 45), and the one that types after the send fails in 32 of 45. Main passes the second only when its own read of the sent draft settles the composer before the save is refused. With this change both pass 45 of 45.

## Fix

```
save refused: DRAFT_ALREADY_SENT
  └─ draft session: latched as already sent (identity kept, epoch + 1)
       · nothing in flight adopts or saves into the sent draft
       · autosave, Send and the From switch wait; edits still count
       · no later refusal replaces the latch
  └─ composer settles it once (createAlreadySentSettlement)
       ├─ read the draft's lifecycle (what was sent)
       ├─ a discard pressed or the composer closed meanwhile ─► stop here
       ├─ notice: "This scheduled email was sent. Your composer has been updated."
       └─ settleTerminal(sent)
            ├─ edits the sent message lacks, draft not empty ─► kept as a new draft
            │    "This email was already sent. Your newer text was kept as a new draft and was not sent."
            └─ otherwise ─► leave the draft, as when a send is observed elsewhere
  └─ the kept draft refused as already sent too ─► reported, not kept again
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts`
- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-identity.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session.test.ts`
- `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-server.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-world.ts`
- `apps/web/tests/email-e2e/ledger/manifest/send.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/states-send2-kept.spec.ts`

## Prior art

_not recorded_
