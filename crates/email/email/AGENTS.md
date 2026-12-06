# email

The core of Email: Gmail and Outlook sync, thread reads, labels, drafts, scheduled
delivery, Focus, invitations and the AI email tools. Feature-gated: check `[features]` before adding a dependency. Hosts compose adapters once; handlers never
rebuild repositories per call. Layers: core, inbound, outbound.

## Checks

- `cargo test -p email_core -p email_inbound -p email_outbound --all-features` (`SQLX_OFFLINE` unset; `outbound` tests need
  `just setup_macrodb`). Boundary rules: the
  [ast-grep tests](../../../docs/development/style-guide.md#email-backend-boundary-checks).

## Gotchas

- Preview queries are planner-sensitive: keep every `OFFSET 0` fence, use
  `= ANY(ARRAY(...))` not `IN (subquery)`, and keep partial-index predicates identical to
  their queries. Extend the `owned_address_read`/`crm_team_read` tests for a new filter.
- Team reads restate CRM privacy in SQL (`dynamic/resolve.rs`, `hidden_veto.rs`); change
  them with `crm_email_thread_allowed` and `entity_access`'s `crm_fut`.
- Made labels are visible only to their inbox's owners and managers; every new label read
  takes the reader. Outlook has no system labels: use `email_message_mailbox_facts`.
- Gmail label writes go through `stage_thread_labels`/`commit_thread_label_write`; only the
  REST and GraphQL label routes write exactly the label given. Spam, Not spam, Trash and
  Restore (and the agent tool's `SPAM`) are folder moves (`move_gmail_thread`): SPAM or
  TRASH paired with INBOX, never alone, decided by `GmailFolderMove::label_writes` and
  staged together by `EmailRepo::stage_gmail_folder_move` under the thread's label-write
  lock. If one can't be queued, the later ones go back (`revert_staged_label_change`).
- A write that changes stored labels requests a search reindex; one that adds labels
  reports `labels_gained`, or routines miss it.
- Gmail push sync reads the stored label catalog (`inbox_sync/stored_catalog.rs`), never
  Gmail's on every push (quota); a refresh that can't run never fails the push. Ids Gmail
  keeps for long-deleted labels are remembered per mailbox (`unlisted_labels`).
- New-mail notification rules live only in `core/src/mailbox/new_mail.rs`. A new route
  that sends or schedules mail keeps `refuse_program_send`.
- A Markdown body (`body_markdown`) is rendered in `prepare_message`, before the HTML is
  sanitized, through `MarkdownBodyRenderer`: the lexical call the `SendEmail` tool's
  `render_body` makes, wired only in `email_service`. Other hosts refuse it; the routes
  answer a failed render with 502.
- Bump `FOCUS_RULE_VERSION` when `decide` or `signals` change; `focus_thread_ids` and
  `focus_for_threads` restate the same membership tests.
- Open `mailbox_pg` transactions with `PgMailboxSync::begin` and link-locking
  `email_pg_repo` writes with its `begin` (5 s `lock_timeout`); no work that grows with
  mailbox size inside one.
- A new Outlook claim that calls Graph skips `needs_reauth` and `mailbox_unavailable_at`
  links; queued-state queries exclude `available_at = 'infinity'`.
- `outlook.*` span fields feed monitoring alerts. `email_links.fusionauth_user_id` is the
  credential holder, not the owner. Invitation snapshots are frozen JSONB.

Docs: `docs/architecture/email-backend.md`, `docs/CRM_EMAIL_PRIVACY.md`.
