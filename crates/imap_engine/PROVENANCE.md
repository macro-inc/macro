# Protocol engine provenance

The behavior port is based on EmailEngine 2.89.0, revision
`48f2fd0744ea0e35e7d39359aa3c547f90eca37a`, from
<https://github.com/postalsys/emailengine>. The corresponding source license is
preserved in [LICENSE_EMAILENGINE.txt](LICENSE_EMAILENGINE.txt). This notice does
not change the upstream license or relicense upstream-derived material.

The Rust implementation replaces EmailEngine's HTTP/admin product, Redis state,
process RPC and webhook delivery with typed in-process ports that `email_service`
calls, PostgreSQL leases and journal, KMS credentials and existing email domain workers. IMAP wire
handling uses `async-imap`; SMTP submission uses the engine's bounded transport.

Behavior derived from the upstream modules includes:

- `lib/email-client/imap/adaptive-idle.js` and `adaptive-idle-store.js`:
  `src/domain/adaptive_idle.rs` and PostgreSQL host observations.
- `lib/bounce-detect.js`, `lib/arf-detect.js`, arrival triage and autoreply checks
  in `lib/email-client/base-client.js`: `src/domain/bounce/`.
- `lib/autodetect-imap-settings.js`: `catalog/providers.toml`,
  `src/domain/discovery.rs` and `src/outbound/discovery/`.
- `lib/email-client/imap/mailbox.js` (`syncOnce` 892, `onOpen` 2215,
  `getStoredStatus` 455, `mailboxStatusFromInfo` 419) and
  `lib/email-client/imap/sync-operations.js` (`isRecentFullSync` 61,
  `hasUidValidityChanged` 73, `hasNoModseqChanges` 86, `canUseCondstorePartialSync`
  97, `canUseSimplePartialSync` 112, `canSkipSync` 122, `getFetchRange` 36,
  `syncFetchedChunk` 510, `gapDeletions` 588, `expungeTrailing` 616,
  `runPartialSync` 639, `runFullSync` 1008), `lib/tools.js` (`compareExisting`
  1082, `validUidValidity` 2508) and `lib/consts.js` (`DEFAULT_FETCH_BATCH_SIZE`
  434): the folder synchronization state machine in `src/domain/sync_core/` and its
  driver `src/domain/service/folder_sync.rs`. `FETCH_BATCH_SIZE` (1000),
  `SYNC_CHUNK_SIZE` (500) and `FULL_SYNC_DELAY` (30 minutes) keep upstream's values;
  the "default: 250" comment at `sync-operations.js:15` is stale upstream.
- Account/folder/message lifecycle, stable identity, submission admission, Sent
  reconciliation and connection reuse: `src/domain/service/` and
  `src/outbound/protocol/`.

## Intentional deviations in folder synchronization

1. Redis hashes and sorted sets become PostgreSQL rows: `imap_folder_state`
   (stored status) and `imap_message_locations` (the message index). Upstream's
   notifications queue and the `hasQueuedNotifications` branches of `syncOnce` and
   `onOpen` are dropped: every page commits its index rows, journal entries and
   identities in one fenced transaction, so nothing is left queued.
2. Full scans page by UID windows (`get_fetch_range` sized from the index and the
   server's remaining density), never by sequence numbers. A UID FETCH of a window
   enumerates every existing UID in it, so stored rows it does not return are
   vanished without upstream's sequence-adjacency check. A window holds at most
   `WINDOW_ROW_LIMIT` (2,000) rows: past it the reader abandons the FETCH on a fresh
   session and the window is narrowed to the 2,000th distinct UID seen and never
   past its midpoint, so every retry at least halves it (at most 32 to one UID)
   whatever order, duplicates or stray UIDs the reply had. Every attempt is
   charged to the folder's budget. Absences are inferred only for completed
   windows. A row without a UID disables deletions for its window, as
   `gapDeletions` does for `unseen != 0`, and owes the folder a full rescan. Rows
   are buffered per window and compared in UID order, so server order does not
   matter.
3. A full scan ends at SELECT's UIDNEXT-1 and the checkpoint stores SELECT's
   counters, so arrivals and changes during a pass are seen by the next one. A
   SELECT without UIDNEXT scans to UID 4294967295. A SELECT without a valid
   UIDVALIDITY (`tools.js:2508`) skips the folder for the pass instead of fetching
   UIDs it cannot key.
4. The full-scan timer is jittered ±20 % per folder so accounts do not scan in
   lockstep.
5. `shouldSeedLostIndex`/`seedMailboxIndex` without a UIDVALIDITY change are
   dropped: PostgreSQL does not evict, and a folder without a checkpoint is a
   first sync. On a UIDVALIDITY change the old incarnation is queued for
   retirement and a full scan re-links its messages by fingerprint, instead of a
   silent reseed. A change seen before the first checkpoint, while a first scan
   holds a stored position of the old epoch, is a rebuild too; upstream compares
   a missing stored value and would full-sync without resetting.
6. `syncOnce` also selects when only HIGHESTMODSEQ moved: upstream sees flag
   changes of its selected folder through untagged FETCH, and Macro keeps no
   folder selected between passes. A STATUS the server refuses (upstream
   `NotFound`: refresh the listing and return) selects the folder; a refused
   SELECT marks it phantom with its own backoff, and the next LIST removes it.
7. Move identity is Macro's: native ids, COPYUID, fingerprints for new UIDs only,
   a ten-minute pending-vanish window, relinking a fresh arrival when its source
   vanishes later, and deletion-showing folders first within a pass.
8. An IDLE change wakes only the IDLE'd folder's pass and a watch only its folder;
   other folders get a STATUS pass every five minutes.
9. A row without FLAGS whose UID the index does not know, in a partial sync or a
   full-scan window, is still fetched as new (its headers are fetched anyway);
   upstream skips it. A MODSEQ-only change is stored on the location and message
   for the next comparison without a journal entry; upstream's `compareExisting`
   ignores MODSEQ and writes nothing.
10. A header too large for the per-message limit (a typed literal-limit error from
    the reader, isolated to its UID), incomplete or unparsable is recorded as an
    unreadable location with its reason, counted in health and retried by repairs
    (14); it never aborts the folder or the account.
11. Upstream's FETCH retry loop (`calculateFetchBackoff`, `checkFetchRetryTimeout`)
    is the actor's reconnect backoff: a failed page ends the pass with earlier
    pages committed and the folder checkpoint unchanged.
12. New mail is fetched in the same bounded UID windows as a full scan, never
    `from:*`; a burst of up to 50 UIDs carries its headers in the window FETCH, a
    larger one fetches headers in sub-batches of at most 1,000 UIDs, each committed
    as its own page; they stop only on the time or transfer limit, since the window
    that found them paid for them. Upstream fetches metadata and processes bodies
    later.
13. Every pass is bounded, for every plan. A folder may spend
    `FOLDER_WINDOW_BUDGET` (64) units of work (windows, abandoned window attempts,
    CHANGEDSINCE chunks and repair batches) and the pass
    `SYNC_ROUND_BUDGET` minus a minute, and bounded work starts only with 16 MiB of
    the session's transfer allowance left. Past any of them the pass yields and the
    actor runs the next round at once. Each plan stores its position with the
    SELECT counters it started from (`imap_folder_state.scan_*`, `scan_kind`): a
    full scan or a new-mail run continues as itself; a CHANGEDSINCE stream is
    abandoned on a fresh session and the sweep restarts from UID 1 as bounded UID
    windows, each `CHANGEDSINCE` the stored MODSEQ (rows already applied compare
    equal), so the one-FETCH fast path stays for normal deltas. The restart is stored
    before the stream's command is sent, so a budget stop, a read error or a
    cancelled round all continue as windows. Every read has an absolute deadline at
    the pass budget: a response still arriving then is dropped (`cut`) and the pass
    yields. Its windows are ordinary `Window` FETCHes: at most `WINDOW_ROW_LIMIT`
    rows (repeated rows count), narrowed past it or at a cut, every attempt charged;
    a narrowed end is stored (`scan_window_end`), so a later round or reload never
    retries the wider window, for full and new-mail windows too. A new-mail window
    takes headers inline only with room for a header reply. Exact-UID FETCHes
    (header batches, their halves after an oversized reply, a lone UID's metadata,
    presence and flag refetches) have their own budget of 256 attempts per folder
    and pass and go out one command per attempt, each granted and charged before
    it is sent and only with room in the session allowance for its worst-case
    response plus the 16 MiB reserve; a header attempt keeps one attempt for the
    presence check of UIDs it may omit, and a reply with nothing queued after it is
    always classified. An abandoned socket is replaced by the next granted command.
    What does not fit stays pending for the next round. Counters are checkpointed
    only when the plan completes. The next SELECT of the same epoch resumes;
    upstream scans to the end.
14. Repairs keep upstream's plan precedence but are scheduled on their own:
    stale rows (a CONDSTORE reply without FLAGS) and pending headers set
    `repair_due` (retried next pass); unreadable headers set `unreadable_due` when
    written (`UNREADABLE_RETRY`, ten minutes). Either makes STATUS select the
    folder, so an unchanged HIGHESTMODSEQ cannot strand them. Repairs read due rows
    with a UID cursor stored across rounds (`repair_after`), so rows that stay owed
    never hide later ones; a round that reaches the end starts over, and rows still
    owed after a whole round wait one poll interval. One presence classification
    serves header and flag refetches: a UID an exact reply leaves out is gone when
    the reply accounted for every row (a pending row is dropped, a known message
    departs with its journal entry) and unknown when the reply had a row without a
    UID (it stays owed and the folder owes a full scan). A clean full scan pays an
    owed rescan when it starts; an incomplete window owes another.
15. Gmail label feeds are Macro's: a visible change of an All Mail message is
    journaled in every feed that keeps it. A new or re-enabled feed is reconciled
    with All Mail's index from both sides, a batch of UIDs at a time with its own
    stored cursor: rows whose labels keep the message are projected, feed rows whose
    All Mail row is gone, holds another message or lost the label are removed, and
    a retained member whose flags or labels changed meanwhile is journaled as
    changed; the batch's canonical folders are recomputed. A removal, by expunge,
    backfill or label edit, is journaled only when no other UID of the message
    stays in the feed, decided once per page against every feed row the page
    removes. A disabled feed keeps its cursor. Every folder persists the mailbox
    its stored rows' UIDs came from (`projection.indexed_source`: its own wire path,
    or All Mail for a feed), with its epoch. A monitored folder publishes its
    entry's path; one that is not monitored keeps publishing the indexed mailbox
    while that mailbox is listed, so excluding or disabling a folder never retires
    its rows by itself. When the published path is not the indexed mailbox while
    rows exist (All Mail shown or hidden, a folder becoming a feed or a mailbox, a
    feed's All Mail moving), and when a feed's label changes, the folder is rebuilt
    in the write that publishes the path: a new projection generation outdates both
    cursor kinds, the old rows are hidden at once by a rebuild job and deleted by
    maintenance, the checkpointed counters, scan position and repair progress are
    cleared, nothing is projected into the folder meanwhile, and its scan or
    backfill starts once the rows are gone, a backfill journaling every row as an
    addition. A stored folder document must carry its indexed mailbox (null when
    it holds no rows); one without it fails to load. No pre-invariant documents
    exist: this schema was never deployed, so there is no upgrade path. A point
    read uses the canonical folder's copy, else any other live copy in a listed
    folder. The reset, the published metadata and the rebuild's progress
    commit together. A feed watch wakes All Mail,
    its physical folder. A missing label set compares as empty, as
    `compareExisting` does, except on a Gmail folder with label feeds: there the
    row, new or known, is refetched, since membership cannot be decided from it.
16. A MOVE without COPYUID records an `imap_move_reservations` row per (folder,
    message) instead of a UID-0 location; two moves into one folder keep both. A
    reservation is claimed only by an arrival in its destination folder: candidates
    are scoped to the destination before their limit, newest first (ties by message
    id, in the index read and the resolver alike), and ignored once
    older than a day. Pending-vanish evidence is not claimed for a message that is
    live or reserved for another folder, both read exactly, so an identical
    independent delivery gets its own id. A reservation is consumed by
    the arrival it resolves, whichever evidence resolved it; when it expires as the
    message's last reference, the message goes too (an app-sent fallback stays).
17. Identity and membership decisions read exactly by full key: changed and
    vanished rows and their label-feed twins by (folder, epoch, UID), folder
    membership and live-elsewhere as existence checks, and the canonical folder of a
    message that left one as an exact choice before any limit. Capped sets
    (`IDENTITY_FANOUT_LIMIT` per digest or message) only feed heuristics such as
    fingerprint candidates. Copies sharing an EMAILID commit in one page, and a
    second UID of an id live in the folder does not change its membership journal.
18. A replaced epoch, removed folder or rebuilt feed is queued
    (`imap_location_retirements`) in
    the transaction that replaces it, and only then: rows Macro wrote for a folder it
    never scanned (a COPYUID destination) are never retired without that evidence.
    Maintenance retires the queue a batch of `MAINTENANCE_BATCH` (1,000) UIDs at a
    time from the job's stored `after_uid`, live rows to pending vanishes and
    unreadable rows deleted (a rebuild's rows are all deleted: they are
    projections), and expires pending vanishes and reservations. Every
    mutating round is fenced. Maintenance runs before the provider is opened, so a
    failing login or LIST cannot postpone it, and again after folder work. Upstream
    deletes a mailbox's keys in one Redis call. Readers treat only a folder's
    current incarnation as membership: rows of a replaced epoch or of an incarnation
    queued for retirement (a removed folder) are never listed, addressed or counted
    as live.
19. A folder whose STATUS is unchanged and owes no work is skipped without a
    SELECT and records its own `imap.sync.folder` span with `folder.decision=skip`.
20. Without CONDSTORE a due full-scan timer wins over new mail: upstream's
    `onOpen` order (`mailbox.js:2324–2349`) runs a partial sync whenever counters
    agree, so continuous arrivals could postpone the only flag sweep forever. With
    CONDSTORE upstream's precedence stays, since CHANGEDSINCE sees flag changes.
21. Folders run starved ones first (not attempted for ten minutes), then
    deletion-showing ones, then the least recently attempted; the attempt is stored
    before SELECT, so a folder whose SELECT keeps failing cannot hold the others
    back. STATUS runs least recently checked first, by a per-folder STATUS cursor
    (`status_checked_at`) that every completed attempt advances, successful or not,
    stored when the phase did not reach every folder. The STATUS phase takes at
    most half of what the pass has left, so SELECT and FETCH keep the rest, and each
    STATUS has 30 seconds. One the slice or the pass cut off keeps its place, so it
    goes first next pass, and the first STATUS of a phase has its full 30 seconds. A
    failed STATUS rotates and ends the phase, and the folders already checked run on
    a fresh session, so neither a slow prefix nor one folder's STATUS can stop the
    others.

## Follow-ups

Tracked Gmail-over-IMAP and boundary work, not done in this branch (Gmail is steered
to the native integration):

- Canonical rewrite notification (audit A5-5): the backfill's canonical recompute
  rewrites message metadata without a journal entry in the surviving memberships,
  so a Changes consumer of All Mail does not learn the new canonical folder or
  version until the message changes again.
- Remap parity (A4-4, A4-5): an initial listing taken mid-rebuild shows a
  partial feed until the journal catches up; identical ids and facts across a
  label-only remap are re-announced as additions rather than kept silent.
- Idle timeout before the pass deadline (A4-2): a response that stays quiet for
  the 60-second read timeout fails the attempt instead of cutting it, so a resumed
  window retries without narrowing; FETCH command writes and reconnects are
  bounded by the round, not the pass deadline.
- Presence as its own phase (A4-7): a presence check that needs more than one
  attempt, or that loses its time or transfer room after the header reply, is
  replayed through the header FETCH on the next repair instead of resuming.
- Query cost (A3-11), below.

Known cost bound (follow-up): fingerprint candidates, `locations_of`, `live_messages`
and the canonical choice read every row of a hot digest or message id before their
limit (about 5,000 rows, 10,190 buffers, 7 ms for 5,000 copies of one message in the
recorded plans), and a dense late Changes cursor bitmap-scans the rest of the folder's
ids (15,000 rows, 10 ms). The work is bounded by the duplicate fanout and the page
range, not by the result limit; index-aligned keyset paths are tracked separately.

Macro-specific authorization, ownership, generation fencing, verified sender
checks and IP egress protection apply at their own domain boundaries. Tests use
synthetic accounts and local mail fixtures; no user mailbox data is included.
