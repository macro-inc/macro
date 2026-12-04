---
pr: 9284
title: "fix(email): send Outlook drafts that already hold an attachment"
date: 2026-11-01
area: "email"
crates:
  - "email"
  - "email_api_client"
paths:
  - "crates/email/src/domain/mailbox/drafts.rs"
  - "crates/email/src/domain/mailbox/drafts/test.rs"
  - "crates/email_api_client/src/domain/models/draft.rs"
severity: user-facing
source: backfilled
---

# fix(email): send Outlook drafts that already hold an attachment

[#9284](https://github.com/macro-inc/macro/pull/9284), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Sending an Outlook draft that has an attachment failed. The attachment
saved, but after Send the composer showed "Sending…", then "Send failed
before delivery", and the draft showed a false "This draft changed in your
mailbox" banner. The same false conflict locked any Outlook draft that
already held an uploaded attachment as soon as it synced again: an edit,
removing one of several files, or "keep this version".

Every re-sync re-enters the coordinator's attachment step. It finds the file
it uploaded earlier by its Content-ID and then required Microsoft Graph's
`size` to equal the file's byte length. Graph reports `size` from MAPI
`PidTagAttachSize`, which counts the attachment's other properties as well as
its content
([PidTagAttachSize](https://learn.microsoft.com/en-us/office/client-developer/outlook/mapi/pidtagattachsize-canonical-property)),
so it is always larger. The check never passed, the coordinator recorded a
conflict, and a pending send was marked failed. Files of 3 MB or more hit the
same check on their first sync, because an upload session's completion is
confirmed by that listing. Gmail sends don't use this coordinator.

## Fix

- `crates/email/src/domain/mailbox/drafts.rs`: an attachment found by its
  Content-ID counts as changed only when Graph reports fewer bytes than the
  file has, or a different name or inline flag.
- `DraftAttachment.size` documents what Graph reports.
- One coordinator test: a re-sync keeps an earlier upload whose Graph size
  counts its properties, and submits the send.

Proof: against a stubbed Microsoft Graph, the real draft coordinator, Graph adapter and Postgres repositories fail a send with a saved attachment on main (`draft_conflict`, attempt `Failed`) and deliver it on this branch, along with an edit, a removal and a 3.4 MB upload; the new test fails on main.

Reviewed with sol-loop: 1 round with gpt-6.1-sol on xhigh. Sol verdict: approved

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
