# crates/email

## What it is

Email: the email domain (sync, threads, drafts, sending, scheduled and focus processing), the Gmail and Outlook API client, its stores, formatting and validation helpers, invite and reminder emails, and Google token handling.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`email`](email/AGENTS.md) | The core of the Email feature: threads/messages orchestration, scheduling and reminders/followups, calendar-invitation extraction, and the AI email tools — hexagonal … |
| [`email/core`](email/core/AGENTS.md) (package `email_core`) | Part of `email`: the domain: models, ports and services. No I/O. |
| [`email/inbound`](email/inbound/AGENTS.md) (package `email_inbound`) | Part of `email`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`email/outbound`](email/outbound/AGENTS.md) (package `email_outbound`) | Part of `email`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`email_api_client`](email_api_client/AGENTS.md) | Provider-neutral email contracts and the Gmail and Outlook adapters. |
| [`email_api_client/core`](email_api_client/core/AGENTS.md) (package `email_api_client_core`) | Part of the Email feature: the provider-neutral half of email provider integrations. |
| [`email_api_client/outbound`](email_api_client/outbound/AGENTS.md) (package `email_api_client_outbound`) | Part of the Email feature: the Gmail and Outlook (Microsoft Graph) adapters for the ports in `crates/email/email_api_client/core`, and the Redis admission gate every … |
| [`email_attachments`](email_attachments/AGENTS.md) | Part of the Email feature: provider, draft and forwarded attachments, their upload claims, document links and SFS mappings. |
| [`email_attachments/core`](email_attachments/core/) (package `email_attachments_core`) | Part of `email_attachments`: which attachments are imported as documents or media, and the SQL predicates built from the same lists. No I/O. |
| [`email_attachments/outbound`](email_attachments/outbound/) (package `email_attachments_outbound`) | Part of `email_attachments`: the attachment statements, on a pool or the caller's connection. |
| [`email_backfill`](email_backfill/AGENTS.md) | Part of the Email feature: backfill jobs, their initialization lease and their completion effects. |
| [`email_backfill/core`](email_backfill/core/AGENTS.md) (package `email_backfill_core`) | Part of `email_backfill`: the `BackfillJobStore` port and the lease and completion rules. No I/O. |
| [`email_backfill/outbound`](email_backfill/outbound/AGENTS.md) (package `email_backfill_outbound`) | Part of `email_backfill`: the Postgres job store. |
| [`email_contacts`](email_contacts/AGENTS.md) | Part of the Email feature: the `email_contacts` and `email_message_recipients` tables — the contacts a message names, the provider's contact sync, and the contact … |
| [`email_contacts/core`](email_contacts/core/) (package `email_contacts_core`) | Part of `email_contacts`: contact normalization, dedupe and read policy behind its ports. No I/O. |
| [`email_contacts/outbound`](email_contacts/outbound/) (package `email_contacts_outbound`) | Part of `email_contacts`: the Postgres statements behind the core's ports and the contact reads. |
| [`email_inbox_state`](email_inbox_state/AGENTS.md) | Part of the Email feature: per-inbox settings and contacts sync tokens. |
| [`email_inbox_state/core`](email_inbox_state/core/AGENTS.md) (package `email_inbox_state_core`) | Part of `email_inbox_state`: the settings and sync token ports. No I/O. |
| [`email_inbox_state/outbound`](email_inbox_state/outbound/AGENTS.md) (package `email_inbox_state_outbound`) | Part of `email_inbox_state`: the Postgres store. |
| [`email_labels`](email_labels/AGENTS.md) | Part of the Email feature: label catalogs, message labels and staged Gmail label writes. |
| [`email_labels/core`](email_labels/core/AGENTS.md) (package `email_labels_core`) | Part of `email_labels`: label rules over statement ports. No I/O. |
| [`email_labels/outbound`](email_labels/outbound/AGENTS.md) (package `email_labels_outbound`) | Part of `email_labels`: the Postgres statements behind the core's ports. |
| [`email_links`](email_links/AGENTS.md) | Part of the Email feature: connected inboxes (`email_links`), their history and Gmail history cursors. |
| [`email_links/core`](email_links/core/) (package `email_links_core`) | Part of `email_links`: the ports and read models. No I/O. |
| [`email_links/outbound`](email_links/outbound/) (package `email_links_outbound`) | Part of `email_links`: `PgEmailLinks` and the transaction-scoped link writes over Postgres. |
| [`email_messages`](email_messages/AGENTS.md) | Part of the Email feature: the `email_messages` rows — provider message ingestion, message reads, flag and delivery updates, scheduled sends and retained deletions. |
| [`email_messages/core`](email_messages/core/) (package `email_messages_core`) | Part of `email_messages`: thread message paging types. No I/O. |
| [`email_messages/outbound`](email_messages/outbound/) (package `email_messages_outbound`) | Part of `email_messages`: the Postgres statements, on a pool or the caller's connection. |
| [`email_reply_writer`](email_reply_writer/AGENTS.md) | Part of Email: writes Mail's Draft reply with a model, hosted by the agent harness (plan check, metering). |
| [`email_reply_writer/core`](email_reply_writer/core/) (package `email_reply_writer_core`) | Part of `email_reply_writer`: the writer service, model choice and prompt. No I/O. |
| [`email_reply_writer/inbound`](email_reply_writer/inbound/) (package `email_reply_writer_inbound`) | Part of `email_reply_writer`: the internal `POST /email_reply/draft` route. |
| [`email_reply_writer/outbound`](email_reply_writer/outbound/) (package `email_reply_writer_outbound`) | Part of `email_reply_writer`: the model call through `agent_loop`. |
| [`email_sfs_mappings`](email_sfs_mappings/AGENTS.md) | Part of the Email feature: which static-file URL each rehosted image source lives at. |
| [`email_sfs_mappings/core`](email_sfs_mappings/core/AGENTS.md) (package `email_sfs_mappings_core`) | Part of `email_sfs_mappings`: the `SfsMappingStore` port. No I/O. |
| [`email_sfs_mappings/outbound`](email_sfs_mappings/outbound/AGENTS.md) (package `email_sfs_mappings_outbound`) | Part of `email_sfs_mappings`: the Postgres store. |
| [`email_thread_summary`](email_thread_summary/AGENTS.md) | Part of the Email feature: the summary a thread shows in a list or search hit. |
| [`email_thread_summary/core`](email_thread_summary/core/AGENTS.md) (package `email_thread_summary_core`) | Part of `email_thread_summary`: the `ThreadSummaryReader` port. No I/O. |
| [`email_thread_summary/outbound`](email_thread_summary/outbound/AGENTS.md) (package `email_thread_summary_outbound`) | Part of `email_thread_summary`: the Postgres reader. |
| [`email_threads`](email_threads/AGENTS.md) | Part of the Email feature: thread rows, their provider identity and the thread state recomputed from their messages. |
| [`email_threads/core`](email_threads/core/) (package `email_threads_core`) | Part of `email_threads`: attachment kinds, search conditions and window read types. No I/O. |
| [`email_threads/outbound`](email_threads/outbound/) (package `email_threads_outbound`) | Part of `email_threads`: the `email_threads` statements, on a pool or the caller's connection. |
| `email_formatting` |  |
| [`email_utils`](email_utils/AGENTS.md) | Part of the Email feature: shared email text handling — HTML sanitization, reply-quote stripping, body parsing, contact name normalization, and sender/generic-address … |
| `email_validator` |  |
| `generic_email_domains` |  |
| `google_token` |  |
| [`imap_engine`](imap_engine/AGENTS.md) | Part of the Email feature: the link-scoped IMAP/SMTP engine `email_service` runs in process. |
| [`imap_engine/core`](imap_engine/core/) (package `imap_engine_core`) | Part of `imap_engine`: mailbox policy, sync journals, submission admission and the typed inbound ports. No I/O. |
| [`imap_engine/outbound`](imap_engine/outbound/) (package `imap_engine_outbound`) | Part of `imap_engine`: Postgres, KMS and the pinned TLS mail transport. |
| [`invite_email`](invite_email/AGENTS.md) | Belongs to notifications: domain models and Askama templates for invitation emails — referral-to-Macro invites, team invites, channel invites, call invites, and the … |
| [`reminders`](reminders/AGENTS.md) | Part of the Email feature. |
| [`reminders/core`](reminders/core/AGENTS.md) (package `reminders_core`) | Part of `reminders`: the domain: models, ports and services. No I/O. |
| [`reminders/inbound`](reminders/inbound/AGENTS.md) (package `reminders_inbound`) | Part of `reminders`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`reminders/outbound`](reminders/outbound/AGENTS.md) (package `reminders_outbound`) | Part of `reminders`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/email/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
