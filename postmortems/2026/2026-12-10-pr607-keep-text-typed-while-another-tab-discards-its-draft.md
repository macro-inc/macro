---
pr: 607
title: "fix(email-compose): keep text typed while another tab discards its draft"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr607-keep-text-typed-while-another-tab-discards-its-draft.md"
severity: user-facing
source: written
---

# fix(email-compose): keep text typed while another tab discards its draft

[#607](https://github.com/macro-inc/macro-internal/pull/607).

## Symptom

A reply is open in one tab when another tab deletes its draft. Text typed in the first tab during the next few seconds brought up "Changes could not be saved on this device · Retry" and a failure toast. These lasted 1 to 10 seconds, then cleared by themselves once the text was kept as a new draft. Back pressed while they showed kept the composer open and needed a second press. No text was lost.

## Root cause

The other tab's discard marks the draft's working copy on this device as being deleted, and removes it once the server delete is done. From then on, the local draft store refuses every write to that copy. The open composer kept writing each edit to it. Each refusal arrived as the generic error for a signed-out session, so the autosave counted it as a failed save on this device, and the composer showed the failure. Only the composer's next lifecycle read noticed the draft was gone and moved the text to a new draft. That read waits for the server delete and a round trip of its own. Back waited on the same refused write, so it failed too.

## Fix

The store refuses those writes with its own `LocalDraftRemoved` error. Both composers settle that refusal at once, through the path a lifecycle read already uses. While the discard is under way, the text is kept as a new draft straight away. Once the copy is removed, one server read, capped at five seconds, tells a delete from a send. The settlement acts only on the draft the refused write was for, and it stands aside during the composer's own discard, send, inbox move, restore or emptied-draft delete.

## How it was found

A dev check of #582 in two phone tabs saw the warning in four of eight runs that typed just after the other tab's delete.

An independent review of the first version found three issues:
- A refusal arriving after the composer's own read had settled the draft acted on the composer's next draft. That showed the warning again, or moved a replacement draft aside.
- The composer's own emptied-draft delete could be mistaken for another tab's discard.
- The server read could hold Back indefinitely.

The fix covers all three. Two of them now have tests.

## Prevention

- In `draft-session-scenarios.test.ts`, for both composers:
  - text typed during another tab's discard, delete or send is kept as a new draft with no save warning;
  - leaving closes at once;
  - a refusal that returns after the composer's own read settled the draft shows nothing;
  - a read that never answers does not hold leaving.

  The scenarios fail without the composer change.
- `local-draft-store.test.ts` pins both refusals, the removed copy and the copy being deleted, apart from the account fence.

Prior art:

- [#582](https://github.com/macro-inc/macro-internal/pull/582) fixed the same warning for a phone reply opened on a draft deleted elsewhere. It left an already open composer to its own read, which is the case fixed here.
- [#10253](https://github.com/macro-inc/macro/pull/10253) and [#10267](https://github.com/macro-inc/macro/pull/10267) kept expected and passing states out of the draft-sync failure banner. A refused write to a copy discarded elsewhere is another such state.
- [#563](https://github.com/macro-inc/macro-internal/pull/563): a refused discard (`delete-failed`) keeps its copy editable. The store accepts writes to such a copy, so it never reaches this settlement.
- [#570](https://github.com/macro-inc/macro-internal/pull/570) and [#596](https://github.com/macro-inc/macro-internal/pull/596) followed cross-tab discards by each id of the copy. The settlement likewise keys on the identity the write was made under.
