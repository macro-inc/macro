# crates/email

Email: the email domain (sync, threads, drafts, sending, scheduled and focus processing), the Gmail and Outlook API client, its stores, formatting and validation helpers, invite and reminder emails, and Google token handling.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`email`](email/AGENTS.md), [`email_api_client`](email_api_client/AGENTS.md), [`email_attachments`](email_attachments/AGENTS.md), [`email_backfill`](email_backfill/AGENTS.md), [`email_contacts`](email_contacts/AGENTS.md), [`email_db_client`](email_db_client/AGENTS.md), [`email_inbox_state`](email_inbox_state/AGENTS.md), [`email_labels`](email_labels/AGENTS.md), [`email_links`](email_links/AGENTS.md), [`email_reply_writer`](email_reply_writer/AGENTS.md), [`email_sfs_mappings`](email_sfs_mappings/AGENTS.md), [`email_thread_summary`](email_thread_summary/AGENTS.md), [`email_threads`](email_threads/AGENTS.md), [`email_utils`](email_utils/AGENTS.md), [`imap_engine`](imap_engine/AGENTS.md), [`invite_email`](invite_email/AGENTS.md), [`reminders`](reminders/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
