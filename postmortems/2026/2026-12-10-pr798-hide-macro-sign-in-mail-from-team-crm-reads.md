---
pr: 798
title: "fix(crm): hide Macro sign-in mail from team CRM reads"
date: 2026-12-10
area: "crm"
crates:
  - "email_outbound"
  - "entity_access_outbound"
  - "email_types"
paths:
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto/sign_in.sql"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access.rs"
  - "crates/types/models/email_types/src/sign_in_email.rs"
  - "crates/types/models/email_types/src/sign_in_email/test.rs"
  - "crates/email/email/fixtures/email_crm_sign_in.sql"
  - "crates/email/email/outbound/src/email_pg_repo/test/crm_team_read/hidden.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test/batch.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "apps/docs/product/crm.mdx"
  - "postmortems/2026/2026-12-10-pr798-hide-macro-sign-in-mail-from-team-crm-reads.md"
severity: user-facing
source: written
---

# fix(crm): hide Macro sign-in mail from team CRM reads

[#798](https://github.com/macro-inc/macro-internal/pull/798).

## Symptom

A member's Macro sign-in emails ("Log into Macro" with its code) showed in a
CRM record's Team email lists when the member's mailbox shared with the team,
for example on a company for Macro's own domain. A teammate with CRM access
saw the subject and could open the thread. A sign-in code signs its recipient
in, so it must never reach anyone else.

## Root cause

CRM team sharing had no rule for Macro's own sign-in mail. The Team read and
the CRM grant in thread access treat it like any other thread. The only rule
that hid it was the reader's own-domain veto, which leaves out a teammate's
thread when every participant is on the reader's domain. That covers readers
whose own address is on Macro's domain, which is why every internal test
account saw nothing. A reader on any other domain passes the veto, because the
sign-in sender is outside their domain. The sign-in sender list already
existed, but only the redaction of program reads used it.

## Fix

A thread with a message from or to one of `SIGN_IN_SENDERS` is left out of
every CRM-scoped Team read, for every reader including the recipient. The
sign-in addresses join the reader's vetoed addresses (`hidden_veto`), which the
read already checks against every sender and recipient of a teammate's thread,
and the reader's own threads get a walk of their own. The CRM grant in the
one-thread, batched and explain statements of `thread_access.rs` refuses the
same threads by the statement's participants. Recipients count, so a reply that
quotes the code in a thread of its own is covered too. The recipient still
reads these threads in Mail. `SIGN_IN_SENDERS` is public and is the single
list for both; a test pins it as lowercase, since the SQL compares lowercased
addresses against it.

## How it was found

A dev walk of a CRM company's Emails tab showed the walker's own sign-in
emails, which raised the question of who else could see them. Teammates on the
same domain could not, and reading the veto showed why readers on other
domains could.

## Prevention

`crm_team_read/hidden.rs` lists the record for Macro's domain as the owner, an
admin and a plain member, in every sort, page size and read path, and expects
only other mail from that domain, with a reply to the sign-in address among the
hidden threads. The thread access tests refuse mail from every sign-in sender,
in either case, and a reply to it, to a member and an admin through all three
statements, and the batch fixture's every-viewer comparison covers a sign-in
thread. With the new clauses disabled, every reader lists every sign-in thread
and all four new tests fail; with only the own-thread walk or only the veto
addresses disabled, the list test fails for the readers that half covers.

## Prior art

- [#508](https://github.com/macro-inc/macro-internal/pull/508)
  `postmortems/2026/2026-12-10-pr508-leave-own-domain-threads-out-of-a-teammates-team-email-lists.md`:
  a CRM email rule must live in both the Team read (`hidden_veto`) and
  `thread_access.rs`, or the list and open-by-id disagree; this fix changes
  both in one PR.
- [#495](https://github.com/macro-inc/macro-internal/pull/495)
  `postmortems/2026/2026-12-10-pr495-stop-unsent-drafts-from-sharing-internal-threads-with-the-team.md`:
  change the one-thread, batched and explain statements together and pin them
  with the batch fixture.
- [#12509](https://github.com/macro-inc/macro/pull/12509)
  `postmortems/2026/2026-12-01-pr12509-scope-batch-and-narrow-the-backend-crm-email-reads.md`:
  introduced `hidden_veto` so the Team list matches thread access.
- [#11022](https://github.com/macro-inc/macro/pull/11022)
  `postmortems/2026/2026-11-17-pr11022-hide-macro-s-sign-in-emails-from-an-agent-s.md`:
  added the sign-in sender list to hide these emails from agent programs; CRM
  sharing never used it.
- [#10834](https://github.com/macro-inc/macro/pull/10834)
  `postmortems/2026/2026-11-16-pr10834-bound-thread-access-checks-to-participant-contacts.md`:
  thread access lookups stay thread-first; the new check reads the thread's
  messages by thread id and their senders by primary key.
