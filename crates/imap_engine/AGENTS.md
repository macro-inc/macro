# imap_engine

## What it is

The IMAP/SMTP engine, a library that `email_service` and its `pubsub_workers`
run in process. `domain` owns binding checks, credential promotion, message
identity, sync journals, draft versions and durable submission admission; its
typed inbound ports (`domain/inbound.rs`) are the only way in; hosts inject the
`ImapProviderHints` port rather than the concrete DNS adapter. `domain/service/inbound.rs`
narrows each port to one `Operation` dispatched through admission and leasing.
`outbound` owns Postgres (including the `imap_config_changed` LISTEN feed), KMS
and the pinned TLS mail transport.

[Upstream provenance and license](PROVENANCE.md) record the port source.

## Boundaries

Every operation is scoped by the link and both generations. Passwords remain
KMS ciphertext outside an immediate provider connection. The email domain owns
user authorization and verified sender identity; the engine never accepts
bearer access to a remote mail server. Keep the inbound ports typed: no JSON
erasure, and the closed `Error` passes to the host unchanged. Ids and counters
are the newtypes in `domain/ids.rs`; read the raw value only at the IMAP wire
and the PostgreSQL boundary. `ToSchema` stays
only on the models the public email API exposes (discovery, settings, refusals).

## Checks

- SMTP reconnect tests generate ephemeral TLS identities with OpenSSL from the dev shell/CI.
- `cargo test -p imap_engine` with SQLX_OFFLINE unset and a migrated local database.
- `cargo check -p imap_engine`.
- Run `cargo test -p imap_engine real_tls_incremental_sync -- --ignored --nocapture`
  for scale evidence against the docker/imap-lab Dovecot server. Each test seeds a new
  unique 1,000/100,000/300,000-message mailbox with MULTIAPPEND, preserves it, and
  reports per-pass time, IMAP round trips and peak RSS for the initial, unchanged,
  one-flag and one-expunge passes through the real driver and PostgreSQL index.
- `domain/bounce/corpus.rs` exercises synthetic DSN, complaint and automated-reply MIME
  shapes offline. The per-host IDLE and folder-health tests run in the same crate.
- Read the [port coverage ledger](../../docs/design/imap-smtp-port-ledger.md) when
  comparing an upstream behavior or changing a recorded compatibility assumption.

## Gotchas

- Retain the original IMAP wire path for commands. The localized role resolver decodes
  modified UTF-7 for display and ranks explicit SPECIAL-USE flags above detected names.
- Fence optional watches, exclusions, role updates and server information to the
  current owner and both link generations. Reconnect advances the preference revision.
- A persisted Unknown submission is never dispatched again. Commit it through
  the `SubmissionFence` immediately before the DATA terminator, never earlier:
  a submission with no outcome must stay replayable. A lost SMTP final
  response or a negative reply after the terminator retains Unknown. After 250,
  commit the acceptance alone first (`record_acceptance`); the Sent projection
  follows and post-send effects replay it. Reconcile only the
  requested draft using one exact Message-ID in an existing Sent folder; never
  treat substring search hits as delivery proof or APPEND to prove an unknown send.
- Every sent draft id retains a readable fallback until the remote Sent copy
  is associated with it. Commit `sent_copy_attempted` through the `AppendGate`
  immediately before APPEND, and clear it on a tagged NO or BAD; later
  reconciliation searches without another APPEND after an uncertain result.
  Load draft Message-IDs and delivery flags during Sync, with full content
  reserved for point reads. Retire frozen submission content after a confirmed
  send's Sent copy is found, copied, or has no Sent folder, retaining the
  Message-ID for correlation.
- Resolve, block private addresses, pin the numeric socket, then validate the
  original TLS hostname. Local endpoint maps are composition-only and forbidden
  outside the local environment.
- Keep locations in the typed `imap_message_locations` table and folder counters in
  `imap_folder_state`; messages, threads, drafts and journals are link-scoped
  `imap_state_entries` rows. Use `StateSelection` for message, draft, upload, recent
  and cursor operations. Sync loads only folders and pending-effect draft Message-IDs and reads
  mailbox rows page by page through `FolderIndex`; never load header documents for a
  scan. Preserve the loaded-row checkpoint when saving so unrelated rows are retained.
  Use `save_health` when only account scalars changed.
- Keep sync decisions in the pure `sync_core` and port EmailEngine decision for
  decision; cite `file:line` and list every deviation in PROVENANCE.md. Checkpoint
  SELECT-time counters, bound full scans at SELECT's UIDNEXT-1, and use UIDs only.
- Hash fingerprints only for new UIDs from header bytes, µs-truncated UTC INTERNALDATE
  and decimal size; resolve them in batches of at most 500 digests and fail the page on
  lookup failure. Match only pending vanishes and move reservations, never a live
  location; a vanished location stays matchable for `VANISHED_WINDOW`.
- Fetch recent-message locations through distinct-key equality probes on
  `imap_message_locations (link_id, message_id)`; the preceding message page caps input at 100.
  Keep the generic plan from scanning every location of a hot link.
- Keep Organization cache-only for catalog enumeration; use LiveOrganization for
  one bounded provider snapshot immediately before conditional mailbox commands.
  Do not persist the read snapshot or weaken Apply's live version check.
- A MOVE without COPYUID records an `imap_move_reservations` row (one per folder and
  message). Never issue a remote command or MIME fetch for it; the next sync of the
  destination consumes it, and maintenance expires it after `MOVE_RESERVATION_TTL`.
- Keep every pass bounded for every plan: windows of at most `WINDOW_ROW_LIMIT` rows,
  a per-folder work budget (abandoned attempts included), a separate exact-attempt
  budget, the round budget and a transfer reserve sized for the next response. Grant
  and charge every wire command of an exact FETCH (halves, metadata fallbacks)
  before it is sent, and bound every read by the pass deadline. Store each plan's
  position with its kind, the selected epoch and any narrowed window end before the
  command or any abandon or error, keep repair and STATUS cursors durable, commit
  wake intent with each page, and retire replaced incarnations only through
  `imap_location_retirements`, queued only on removal, epoch or feed-source
  evidence. Decide rebuilds from the persisted indexed mailbox
  (`projection.indexed_source`), never from monitored/physical/label flags: a
  published path other than the indexed one while rows exist is a rebuild with a
  new projection generation, and monitoring changes alone never retire rows.
  Commit a reset with the progress it owes. The address-space property test in
  `src/domain/service/test/folder_sync/address_space.rs` covers catalog
  transitions; extend it when adding one. Readers treat only a folder's current, unqueued
  incarnation as membership. Decide identity and membership from exact-key reads; capped sets
  (`locations_of`, `candidates`) are heuristics only. Engine tests shrink budgets with
  `Engine::with_sync_limits`.
- Keep the bounded full folder catalog for filing and role ancestry. Preserve the
  separate physical scan state (`monitored`) and framework feed admission (`syncEnabled`):
  excluded Gmail All Mail still supplies fresh metadata to its derived Inbox feed.
  Schedule at most 200 feeds from the 1000-entry catalog, prioritizing roles and owner preferences.
- Gmail scans All Mail, Spam and Trash and derives label feeds with shared header
  storage. Keep virtual feed locators on the physical All Mail path, preserve native
  ids and hash label membership in organization versions.
- Pass committed physical folder state into every IDLE watch. Compare SELECT's
  UIDVALIDITY, UIDNEXT, EXISTS and CONDSTORE watermark; consume unsolicited changes
  queued before the IDLE continuation. Use an absolute deadline independent of
  keepalives. Learn only from a completed IDLE interval or a disconnect
  after the server arms IDLE.
  Re-arm quiet watches without a scan. An IDLE or watch change runs only that folder's
  pass; a five-minute STATUS pass and each folder's jittered full-scan timer cover the rest. See the [watch cadence and fallback trade-offs](../../docs/architecture/imap-engine.md).
  Retry BaselineUnavailable with growing backoff under the owner heartbeat,
  before acquiring a command lease.
- Spare IMAP and SMTP sockets belong to an exact link and both generations. Evict
  them on disconnect, failed commands and bounded idle/age maintenance. Keep each
  synchronization and IDLE cycle on a fresh independent connection.
- Check a pooled SMTP socket with bounded RSET before reuse. Retry a transport
  failure once on a fresh socket only before the terminator; keep the frozen send identity.
  Start the shared 60-second deadline at request admission and retain it through connection and envelope commands; skip a retry with less than 30 seconds left.
  Return typed `SendUnavailable` when neither attempt submitted message data.
- Drain STORE completion codes explicitly: RFC7162 `MODIFIED` means Conflict even
  when the tagged status is OK.
- Preserve the protocol source/literal limits. Run the ignored protocol tests against
  the local Dovecot lab and optional Stalwart profile for actual TLS interoperability,
  socket isolation, final-reply loss and Sent-copy reconciliation.

- Retain active local scheduler bindings before filling free capacity from
  unowned or expired accounts. A truncated candidate page is not the active
  account catalog; an actor that loses its first ownership claim must exit.
- Negotiate SMTPUTF8 for internationalized envelopes or MIME headers and
  8BITMIME for 8-bit data before sending MAIL. Unsupported capabilities are
  definite rejections; a lost DATA acknowledgment remains Unknown.

- Return a definite pre-DATA SMTP refusal immediately; discard its socket without
  waiting for RSET, so cleanup cannot turn rejection into an uncertain timeout.
- Classify explicit IMAP authentication response codes before diagnostic prose.
  SMTP authentication replies are separate from submission replies: 535 rejects
  credentials, temporary failures and transport closes never imply bad passwords.
  Trace closed stage/error fields only; never emit login commands or provider text.

- Keep discovery hints domain-only. Use validated email identities for discovery
  without rewriting user-supplied protocol usernames.
- Preserve owner and command lease fences through admission, reads and shutdown.
  Deliver durable host callbacks after releasing the command lease and acknowledge
  only the observed notification revision.
- Pass the host's task tracker, shutdown token and verification scope key explicitly.
  After shutdown starts an in-flight SMTP submission runs for at most the
  host's `with_shutdown_drain`: dropped before the terminator fence it stays
  replayable, after it Unknown, and a 250 being saved always finishes its save.
  The scheduler admits no account once shutdown starts.
  `ImapDrafts::submit` spawns an admitted send on that tracker, so a dropped
  caller never abandons it; tests that simulate a killed process use
  `Engine::submit_untracked`.
  See the [engine architecture](../../docs/architecture/imap-engine.md) for
  admission, response budgets, credential recovery and verification quotas.
