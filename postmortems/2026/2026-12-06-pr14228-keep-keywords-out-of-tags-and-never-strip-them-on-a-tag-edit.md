---
pr: 14228
title: "fix(imap): keep $ keywords out of tags and never strip them on a tag edit"
date: 2026-12-06
area: "imap"
crates:
  - "imap_engine"
  - "email"
  - "email_service"
paths:
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/commands.rs"
  - "crates/imap_engine/src/domain/models.rs"
  - "crates/imap_engine/src/domain/service/folder_sync/gmail_feeds.rs"
  - "crates/imap_engine/src/domain/service/organization.rs"
  - "crates/imap_engine/src/domain/service/organization/test.rs"
  - "crates/imap_engine/src/domain/service/test/folder_sync.rs"
  - "crates/imap_engine/src/outbound/protocol.rs"
  - "crates/imap_engine/src/outbound/protocol/test.rs"
  - "docs/architecture/imap-engine.md"
  - "services/email_service/src/outbound/email_api/imap.rs"
  - "services/email_service/src/outbound/email_api/imap/test.rs"
  - "postmortems/2026/2026-12-06-pr14228-keep-keywords-out-of-tags-and-never-strip-them-on-a-tag-edit.md"
severity: user-facing
source: written
---

# fix(imap): keep $ keywords out of tags and never strip them on a tag edit

[#14228](https://github.com/macro-inc/macro/pull/14228), merged 2026-12-06.

## Symptom

On IMAP inboxes, server and client keywords such as `$HasAttachment`, Fastmail's `$X-ME-Annot-2` and `$IsTrusted` showed up as user tags, and editing a message's tags could remove those keywords from the server.

## Root cause

Every keyword-to-tag path treated any flag not starting with `\` as a user tag (`gmail_feeds::tags`, `organization::apply_facts`). The write path used the same rule: `keyword_changes` removed `$` keywords missing from the requested tag list, and the guarded `UNCHANGEDSINCE` replacement rebuilt the flag list from `\` flags plus the tags, dropping every `$` keyword. Tags already imported stayed: engine tags are recomputed only on a flag change, ingest replaces message labels only on re-ingest, and IMAP tag catalogs are never pruned.

## Fix

`is_user_keyword` (neither `\` nor `$`) now decides tags on every read and write path. Edits never add or remove `$` keywords, and the guarded replacement carries them back. Gmail labels keep their own rules. A catalog-stream hook removes already-imported `$` tags locally, in small batches with a thread reindex, and skips Gmail servers.

## How it was found

`$` tags were noticed on a connected Fastmail inbox on dev.

## Prevention

Protocol, organization and folder-sync tests pin the keyword policy for reads and both write paths. Service tests cover the cleanup, its reindex, and the Gmail skip.

## Prior art

None found. The IMAP engine had no earlier keyword or flag fix; #11288 and #8791 (Gmail/Outlook label assumptions crossing providers) are related in spirit only.
