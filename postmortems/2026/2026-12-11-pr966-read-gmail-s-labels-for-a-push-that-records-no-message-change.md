---
pr: 966
title: "fix(email): read Gmail's labels for a push that records no message change"
date: 2026-12-11
area: "email"
crates:
  - "email_core"
  - "email_api_client_core"
  - "email_service"
  - "email_e2e"
  - "gmail_emulator"
paths:
  - "crates/email/email/core/src/mailbox/inbox_sync/gmail_message.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/import_ports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/stored_catalog.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/history.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/email/core/src/mailbox/label_catalog_look.rs"
  - "crates/email/email_api_client/core/src/models/changes.rs"
  - "crates/testing/email_e2e/AGENTS.md"
  - "crates/testing/email_e2e/coverage/checks.tsv"
  - "crates/testing/email_e2e/coverage/proofs.tsv"
  - "crates/testing/email_e2e/src/macro_services.rs"
  - "crates/testing/email_e2e/tests/search.rs"
  - "crates/testing/email_e2e/tests/state_labels.rs"
  - "crates/testing/email_e2e/tests/sync_ingestion.rs"
  - "crates/testing/gmail_emulator/src/lib.rs"
  - "crates/testing/gmail_emulator/src/mailbox.rs"
  - "crates/testing/gmail_emulator/src/test/push.rs"
  - "docs/agent-guide/email.md"
  - "feature-flags.json"
  - "postmortems/2026/2026-12-11-pr966-read-gmail-s-labels-for-a-push-that-records-no-message-change.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outlook_flags.rs"
  - "services/email_service/src/pubsub/inbox_sync/worker.rs"
  - "services/email_service/src/pubsub/label_write_sim/world.rs"
severity: user-facing
source: written
---
# fix(email): read Gmail's labels for a push that records no message change

[#966](https://github.com/macro-inc/macro-internal/pull/966), opened 2026-12-11.

## Symptom

A Gmail label created, renamed or deleted in Gmail within five minutes of Macro's last read of the inbox's labels did not reach Macro until a later look or new mail: a new label couldn't be picked (an Email labeled routine, the sidebar, label suggestions), a renamed one kept its old name, and a deleted one stayed listed. On dev, a label made in Gmail 25 seconds after the picker's read was missing for five minutes; labels deleted inside the window lingered about twelve minutes.

## Root cause

Gmail notifies the watch for a label change but records no history for it. Inbox sync reads Gmail's label list on a push only once per five-minute catalog window (or for a label a message names that Macro lacks), so the push for a label change inside the window read nothing, and a mailbox that got no more mail kept the old list until a look after the window.

## Fix

A push whose history read moves Gmail's history id but records no message change reads the label list at once, after its cursor and work are stored, inside the window too (`stored_catalog::refresh_for_unrecorded_change`, its own `inbox_sync.label_catalog_change` span), unless the window's read already ran for that push. Mail always comes back as history records, so a burst of mail still reads the list once per window, the window's purpose (#13731); extra reads scale only with label and settings changes. Like the window's read, it never fails or requeues the push, and reading labels writes nothing to Gmail, so it can't cause another push. The read sits behind the `enable-gmail-label-change-reads` service flag, on in dev and off in prod until a dev round trip, and the push span records `history.changes` so the share of empty pushes can be measured before it is widened.

## How it was found

A dev check of an Email labeled routine: a label created in Gmail right after opening the label picker couldn't be picked for five minutes.

## Prevention

- Unit tests pin the read for an empty push inside and outside the window, no read for mail inside the window or for a push whose history id didn't move, a failed read that still accepts the push, and the flag's switch off.
- An email e2e scenario creates, renames and deletes a label in Gmail inside the window and checks each reaches Macro and the open app through its own notification. It failed at the create with the new read taken out.
- The Gmail emulator can lose a mailbox's notifications on purpose (`lose_notifications`), so scenarios that need a label change to go unread (the look, a mail push after the window finding a missed label, a label first named by mail) say so instead of relying on the window; the scenario for labels changed in Macro keeps Gmail's notifications of Macro's writes and checks their reads tell nobody again.
- Remaining gap, by design: a label change that Gmail coalesces with mail in one history read still waits for the window or a look.

## Prior art

- [#13731](https://github.com/macro-inc/macro/pull/13731): added the five-minute catalog window because reading labels on every push filled the mailbox's Gmail budget and throttled label writes; kept here for mail pushes.
- [#916](https://github.com/macro-inc/macro-internal/pull/916): the label look, which covered this case only after the window passed.
- [#888](https://github.com/macro-inc/macro-internal/pull/888): announces a catalog change found by inbox sync to the owner and delegates; the new read reuses it.
- [#941](https://github.com/macro-inc/macro-internal/pull/941): the emulator began notifying on label changes, as Gmail does, which exposed this path.
- [#13756](https://github.com/macro-inc/macro/pull/13756) and [#13748](https://github.com/macro-inc/macro/pull/13748): the other limits on label reads and writes per mailbox, unchanged.
