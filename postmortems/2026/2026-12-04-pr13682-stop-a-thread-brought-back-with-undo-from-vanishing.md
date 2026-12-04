---
pr: 13682
title: "fix(email): stop a thread brought back with Undo from vanishing for a moment"
date: 2026-12-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/email-view/queries/use-focus-email-source.ts"
  - "apps/web/src/lib/queries/email/integration.test.ts"
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "postmortems/2026/2026-12-04-pr13682-stop-a-thread-brought-back-with-undo-from-vanishing.md"
severity: user-facing
source: written
---

# fix(email): stop a thread brought back with Undo from vanishing for a moment

[#13682](https://github.com/macro-inc/macro/pull/13682), merged 2026-12-04.

## Symptom

After Trash and then Undo in Mail, the thread came back, vanished for a fraction of a second, then returned. It happened most on phones, where the cache worker is often busy.

## Root cause

- An Undo made before the cache queued its Trash requests the restore at once.
- The restore takes the Trash's place in the queue only after the Trash's enqueue is answered, and that answer can come seconds late.
- The Trash's prediction then lands after the Undo, and it sets `inboxVisible: false` on a record that is still in the list.
- The Mail source's inbox-tab check drops rows whose record is done. The row stayed out until the restore's own prediction was read.
- The restore hold covered only list membership, not a field change on a row that was still listed.

## Fix

- Until a restore is answered, its hold counts the threads it brings back to the inbox as there. These are the threads its restore point read from the inbox. A hold left unanswered ends after 30 seconds, and the count ends with it.
- The Mail and Focus sources show those threads as not done (`createEmailRestoreInboxProjection`).
- A Done takes its threads out of that count and leaves the rest of the hold in place. A refused Done gives them back, unless the hold has changed since.

## How it was found

Logpoints on dev:
- In `selectEmails`, the thread's `done` turned true when the Trash's late enqueue landed, and false again when the restore's enqueue landed.
- In the live query's data memo, the row never left the list's data.

An independent review of the first version found two problems:
- Releasing the whole hold on a Done also let the Trash's deletion through early.
- Keeping done rows for the hold's full 30 seconds also kept threads archived elsewhere.

## Prevention

These tests fail without the fix:
- The Mail source tests hold a restore, then mark the thread done as a late Trash prediction would. They expect the row to stay and to read as not done, also under the Not done filter and in an inbox search. Once the restore is answered, they expect the row to go.
- The archive integration tests check that a Done ends the inbox count but not the hold, and that a refused Done gives its thread back unless the restore was answered meanwhile.

The mailbox state tests check that only threads read from the inbox are counted, through the real Undo order.

## Prior art

- #13290 added the restore hold for list membership. This fix extends it to a thread's done state.
- #13331 kept Trash holds until the restore is queued.
- #13519 had the restore take the unsent Trash's place in the queue. That made the restore wait for the Trash's enqueue answer, the wait this fix covers.
- #13074 fixed restore predictions that cleared sort fields.
