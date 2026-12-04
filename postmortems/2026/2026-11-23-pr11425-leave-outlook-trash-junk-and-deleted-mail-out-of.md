---
pr: 11425
title: "fix(search): leave Outlook trash, junk and deleted mail out of search"
date: 2026-11-23
area: "search"
crates:
  - "email_db_client"
  - "email_e2e"
  - "models_email"
  - "search_processing_service"
paths:
  - ".sqlx/query-8bdb426a2c3c87270135a64a0a627551ba7fc212b887112f939cce7db3ada0ad.json"
  - "crates/email_db_client/src/messages/get_parsed_search.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/search.rs"
  - "crates/models_email/src/email/service/message.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): leave Outlook trash, junk and deleted mail out of search

[#11425](https://github.com/macro-inc/macro/pull/11425), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Trashing an Outlook thread from Macro never took it out of search. Macro already publishes the same thread events for an Outlook organization command as for a Gmail label write (`thread_trashed`, `thread_spam_changed`, then `threads_reindex_requested`), and the indexer handles them. The reindex they trigger is where the mail survived: the indexer decided whether a message was trash or spam from its `TRASH` and `SPAM` label rows, and Outlook messages have no system labels. Their folder state lives in `mailbox_state` and, while a command is pending, in `email_pending_mailbox_state`. So every reindex wrote trashed and junked Outlook mail back into the index.

The same check missed three more cases:
- trash and junk made in Outlook itself;
- Outlook mail deleted at the provider (`provider_missing`);
- a thread reported as junk from Macro.

## Fix

- The three search message loaders in `email_db_client` read each message's mailbox facts and set `ParsedSearchMessage::excluded_from_search` on the messages in Trash or Junk, or gone at the provider. The loaders are by id, by thread ids, and the paginated one.
- The facts come from the `email_message_mailbox_facts` view. The Mail lists and thread metadata already read it. It folds Gmail labels, Outlook folder state and pending organization commands into one answer, so a pending trash counts immediately and a pending restore counts as restored.
- `search_processing_service` deletes such a message on a thread reindex and skips it on a message upsert. That replaces the label check for both providers.
- Gmail behaves as before: its trash and spam facts come from the same labels.

## How it was found

_not recorded_

## Prevention

- `email_db_client`: one test seeds a message for each exclusion source and checks all three loaders. The sources are a Gmail `TRASH` label, Outlook trash state, a pending junk command, a provider-missing message, and a pending restore of a trashed message, which must stay searchable. It also checks that the lookup leaves out an id with no stored message.
- `search_processing_service`: the disposition unit test, now driven by the facts rather than labels.
- `email_e2e` `search`: `{gmail,outlook}_a_thread_trashed_or_junked_in_macro_leaves_search`. It trashes one thread and reports another as junk through the thread state route, and waits until search finds only the third. With the indexer's old label check put back, the Outlook scenario fails on both tries, and search keeps finding both threads. That break is recorded in `coverage/proofs.tsv`.

## Prior art

_not recorded_
