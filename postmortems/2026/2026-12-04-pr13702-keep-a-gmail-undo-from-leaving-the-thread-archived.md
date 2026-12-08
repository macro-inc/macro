---
pr: 13702
title: "fix(email): keep a Gmail Undo from leaving the thread archived"
date: 2026-12-04
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email/src/domain/models/label.rs"
  - "crates/email/src/domain/models/mailbox_action.rs"
  - "crates/email/src/domain/models/mod.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/label.rs"
  - "crates/email/src/outbound/email_pg_repo/mailbox_action.rs"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "postmortems/2026/2026-12-04-pr13702-keep-a-gmail-undo-from-leaving-the-thread-archived.md"
severity: user-facing
source: written
---

# fix(email): keep a Gmail Undo from leaving the thread archived

[#13702](https://github.com/macro-inc/macro/pull/13702), merged 2026-12-04.

## Symptom

After Trash and then Undo on a Gmail thread, the thread came back to the inbox and then vanished a few seconds later. It was in neither the inbox nor Trash: it had been archived, at Gmail as well as in Macro. Report spam followed by Not spam could end the same way.

## Root cause

- Trash, Restore, Report spam and Not spam each read the thread's messages, decided which label writes to make, and then staged two label writes, each in its own transaction.
  - Trash adds TRASH, then removes INBOX.
  - Restore adds INBOX if received mail is in Trash, then removes TRASH.
- The thread's label-write lock covered each write on its own. It did not cover the read, and it was free between the two writes.
- An Undo that reached the server while its Trash was still running could interleave with it, and two orders end with neither label:
  - The Trash added TRASH. The restore read the thread with INBOX still on, so its INBOX write changed nothing and sent nothing to Gmail. The Trash then removed INBOX, and the restore removed TRASH.
  - The restore read the thread before the Trash added TRASH and skipped INBOX. The Trash then removed INBOX, and the restore removed TRASH.
- It took a slow server to show: the Trash's request was still running when the Undo arrived.

## Fix

- `GmailFolderMove::label_writes` decides a move's label writes from the thread's messages. The rules are the ones the four actions had.
- `EmailRepo::stage_gmail_folder_move` takes the thread's label-write lock, reads the messages, decides and stages every write in one transaction. All of it runs on that transaction's connection.
- A move sent while another is staged now waits for it, and then decides from the state the whole move left.
- The writes are still sent to Gmail one by one, in order. When one can't be queued, the writes staged after it are reverted too.

## How it was found

- On dev, a thread trashed and then restored with Undo ended with neither INBOX nor TRASH. Gmail's own sync, a few seconds after the restore's answer, read the message from Gmail with neither label.
- The Trash's request failed in the browser with a network error but still reached the server. The restore went out 1.8 seconds after it, while dev's storage service took 2 to 11 seconds per request.
- Neither request's spans were kept. The interleavings above come from reading the code: the decision and the two writes had no lock in common.

## Prevention

These tests fail without the fix:
- The Trash test and the Report spam test hold the first move's Gmail send until its Undo has run. They expect the thread back in the inbox, and the newest pending Gmail writes to leave INBOX on and the folder label off.
- The restore test holds the thread's lock with a Trash's writes uncommitted. It expects the restore to wait, then bring the thread back to the inbox.

The model test checks the writes each move decides.

## Left out

The order in which Gmail applies the writes is not fixed by this change. Writes on different labels are never ordered against each other, and on one label a newer write waits only for older ones that have not been sent yet, so two writes can be on their way to Gmail at once. If a Trash's TRASH write reaches Gmail after its Undo's INBOX write, Gmail drops INBOX as the TRASH lands. That is tracked separately.

## Prior art

- #12917 made Restore add INBOX before removing TRASH, and Trash remove INBOX.
- #11283 made Report spam and Not spam move the thread between the inbox and Spam.
- #13519 had an Undo take an unsent Trash's place in the web app's queue, so the server gets both requests only when the Trash was already sent, the case this fix covers.
