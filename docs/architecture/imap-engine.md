# IMAP and SMTP engine

The `imap_engine` library connects existing user-owned mailboxes to Macro. It
runs in process inside `email_service` and its `pubsub_workers`, with its own
PostgreSQL tables and connection pool; there is no separate IMAP service.
`email_service` remains the public API and owns account authorization, verified
sender identity, entitlements, connection reservations, mailbox projections and
commands. See [email backend](email-backend.md) for the shared mailbox workers.

## Boundaries and credentials

`imap_engine_core` owns the closed operations, identity and journal rules,
credential binding, draft versions and submission admission. Its ports describe
persistence, credential encryption, provider transport, discovery, settings,
host notifications and configuration changes. Its inbound ports are typed
traits in `core/src/inbound_ports.rs`: `ImapAccounts`, `ImapMailbox`, `ImapCommands`,
`ImapDrafts` and `ImapRuntime`. Every account call takes the exact binding (link
and both generations) and its admission class; errors are the engine's closed
`Error`, passed to the email gateway as is. PostgreSQL, KMS, DNS and mail
sockets live in outbound adapters. `email_service::composition::imap` builds one
engine per process; `pubsub_workers` runs its scheduler, account actors and
IDLE on the workers' task tracker and shutdown token, and the API builds the
engine without running it.

Identifiers and counters are distinct types in `core/src/ids.rs`, from the ports
through `sync_core` to the adapters. `Uid`, `UidValidity` and `UidNext` are
nonzero (RFC 3501), `ModSeq` is nonzero and fits PostgreSQL's `bigint`
(RFC 7162), and `PartPath` is a one-based MIME section path of bounded depth.
`FolderId`, `MessageId` (drafts keep theirs when sent) and `ThreadId` are
nonempty, bounded and free of control characters. `SyncGeneration`,
`GrantGeneration`, `FolderGeneration` and the opaque `JournalPosition` cannot
be swapped for one another. Raw values are read only at the IMAP wire and the
PostgreSQL columns; a stored value outside its rule is corrupt state, and the
email gateway treats a provider id the engine could not have issued as naming
nothing.

The public connect route requires a personal session cookie or the signed-in
app's personal access token. A user may connect any number of IMAP inboxes at
any address. Credentials for hosts the user picked prove access to that
account, not ownership of the address, so an IMAP link is its owner's private,
non-exclusive claim: connect checks conflicts only against links the owner
holds or can access, another user's link at the same address is invisible to
it, and that link never blocks anyone's Gmail or Outlook connect. A reconnect
reads its link by id and keeps the stored address. Verification produces an
expiring owner-bound token; promotion binds it to exactly one link. Concurrent
or retried public connections use durable reservations and provider conflicts
cannot silently replace an existing Gmail or Outlook inbox. Generation changes
fence old commands, settings edits and connection owners. A delivery
commits its Submitting checkpoint before the provider call. Reconnect rebinds
the draft without removing that checkpoint or clearing schedule processing.
A replacement worker replays Submit for a delivery left Submitting: the engine
returns the outcome it committed, or submits the frozen message if it never
reached the terminator. Once the engine reported an outcome (Confirming), the
worker only reads provider state.
Engine promotion retains the separate durable SMTP submission outcome.

Passwords are encrypted with a dedicated KMS key and an encryption context bound to
the owner's digest (KMS logs the context, and a user id holds an address), the
link and the credential purpose. They are absent from ordinary email link
models, settings responses and logs. Disconnect removes credentials and provider state;
old notifications and receipts cannot revive the link.

Verification admission counts two fifteen-minute windows. Each owner may try
ten verifications. Each provider host has a cap of one thousand rejected
logins across owners: only a login the server rejects counts against it, and
verification for that host is refused while it is at the cap. Nothing one
owner does counts against another owner's attempts, so trying someone's
username cannot lock them out. Discovery, which accepts any typed domain, has
its own window of thirty per owner. Owner and discovery pseudonyms use
separate HMAC-SHA256 purpose labels. At startup, HMAC-SHA256 derives its subkey
from email_service's `INTERNAL_API_KEY` with the context
`macro/imap/verification-scope/v1`;
Engine retains only the zeroized, redacted subkey. No new secret is configured.
Any auth-key rotation resets owner buckets once, while host buckets remain
unchanged. Earlier rows are left to the
existing bounded age-based cleanup.

## Move identity

Locations are typed rows in `imap_message_locations`, keyed by
`(link_id, folder_id, uid_validity, uid)`, with a checked 32-byte SHA-256
fingerprint, the flags, MODSEQ and Gmail labels seen at the last comparison,
`fresh_since`, `vanished_at` and an optional `unreadable_reason`. One domain
function hashes header bytes, UTC INTERNALDATE truncated to microseconds and the
decimal RFC822.SIZE, and only for UIDs the index does not know.

An arriving UID takes, in order: the draft id its Message-ID belongs to (the Sent
copy of a Macro send), X-GM-MSGID or EMAILID, the id of a pending-vanish location
or move reservation with the same fingerprint, or a fresh id. A MOVE without
COPYUID records an `imap_move_reservations` row per destination and message.
Pending-vanish evidence of a message live elsewhere is never claimed, so an
identical independent delivery takes its own id. Macro's own
MOVE with COPYUID writes the destination location directly, so it is never an
arrival. A vanished location stays matchable for ten minutes (`VANISHED_WINDOW`);
the folder journal records the removal at once, and the message row is deleted
only when the window passes without a live location. When a vanish is seen after
its destination (for example, an Inbox IDLE pass sees the arrival before the
five-minute STATUS pass sees the source), the fresh-id arrival is relinked to the
older id: its location takes the old id, the fresh message row goes, and both
folders' journals record it. A message still live elsewhere is never relinked, so
a copy keeps its own id. Within a pass, folders whose STATUS counters show an
expunge are synchronized first. Candidates are read through batches of at most
500 distinct digests on the fingerprint index, and a lookup failure fails the
page instead of meaning no match. `sync_core::identity` holds this logic as pure
functions with a property test over random move/copy orders.

## Mail transport and state

Transport resolves and validates every remote address through the shared
`egress_guard` classifier, pins the selected numeric socket and verifies TLS
against the requested server name. IMAPS and SMTPS use implicit TLS; IMAP143 and
submission587 require STARTTLS before authentication. Discovery supplies proposed
possible endpoints. Owners confirm their hosts before either login. After both
logins succeed, the credential record also retains a closed list of negotiated
IMAP capabilities, SMTP extensions, the verification time and the advertised
SMTP size limit. The owner settings view exposes these facts without server
banners or credentials. An older record gains these fields on reconnect.

Connection ownership is a renewable database lease, separate from the bounded
operation lease. This lets separate replicas serialize changes without
waiting for a long-lived IDLE connection to finish. Every repository operation
checks the link and both generations. Folder/message identifiers and associations
are account-scoped. A durable per-folder journal feeds Macro's existing stream
reconciliation. MIME is retrieved lazily and parsed with explicit size/depth
bounds; a corrupt message must not prevent the next message from synchronizing.

Drafts and uploads are engine-side staging. Sending freezes the approved
content and Message-ID before SMTP, with no outcome. The transport writes the
DATA body without its terminating dot, then a fence commits Unknown under the
command lease (the save rechecks the lease, both generations and the
revision); only then does it send the dot. A peer that never received the dot
cannot accept the message, so every failure up to the fence is a definite
non-submission and the draft stays replayable with the same identity: the
email coordinator replays Submit for a delivery it had started, and the engine
returns any outcome it already committed. Explicit 4xx/5xx refusals before
DATA fail the attempt. A negative or lost final response after the dot remains
Unknown rather than being retried as a fresh send. On 250 the first action is
a fenced write of the acceptance alone, retried briefly under the same lease;
pooling the connection and the synthetic Sent message follow, and post-send
effects replay that projection if it was lost. SMTP telemetry records only phase and reply class.
Pooled SMTP sessions receive a three-second RSET check before reuse. A transport
failure before the terminator gets one fresh-connection retry using the same frozen MIME
and send identity. Admission, connection setup and envelope commands share one 60-second
deadline; a retry needs at least 30 seconds remaining. The DATA body and the
final reply share the absolute six-minute deadline from admission; expiry
before the fence is a definite non-submission and after it remains uncertain. An
admitted Submit runs on the engine's task tracker, so a caller that stops
waiting (a cancelled worker unit) never abandons it. The composition root
supplies its tracker and shutdown token explicitly;
shutdown refuses unadmitted sends with the typed `ShuttingDown` error, and a
fence reached during shutdown abandons the terminator the same way, while
preserving any prior sticky outcome. The email worker replays both.
Its first command-lease renewal is after sixty seconds; a concurrent heartbeat
bounds each database renewal at ten seconds, so it cannot stop polling SMTP or
its single transport deadline. Renewal failures are counted and logged while
SMTP continues, since Unknown already prevents resending. A failed final
save leaves that durable Unknown in place and the email coordinator confirms
without submitting again. Folder preferences have their own revision so an
edit can fence an outdated folder snapshot while a different command continues.
Accepted drafts keep Sent-copy and Answered effects pending. The Sent copy
commits `sent_copy_attempted` only immediately before APPEND, after login,
search and the capability check, so a failure before then retries. A tagged NO
or BAD stores nothing and clears the attempt; only an APPEND whose outcome is
lost stays attempted, is searched for without another APPEND, and is reported
as `imap.sent_copy.state = unresolved`. The sync owner
reconciles them within a separate budget after committing and notifying the
pass. A durable cursor selects the next pending draft on each round,
including after a timeout or an unreadable record. A failure there leaves
the settled submission and sync result intact.
The engine stores frozen submission content and complete fallback Sent source in
separate rows. Synchronization loads their metadata, while a point read loads the
one source it needs. A confirmed provider Sent copy retires the frozen payload
and supersedes any local fallback. The draft retains its exact Message-ID.
In `pubsub_workers` the engine's tracked work shares the workers' drain: the
draft loop finishes its current unit within 90 seconds and the ECS stop timeout
is 120 seconds; a process cut-off after the fence retains Unknown. Exhausted pre-body connection failures return the closed
`SendUnavailable` category: the email coordinator fails that attempt visibly,
clears its submitting marker, and releases later work on the same link. A
transient engine error does not carry this certainty: the delivery stays
Submitting and the next claim replays the idempotent Submit.
The durable code remains `send_rejected`; an optional `send_rejection_reason`
checkpoint field carries the shared closed reason and is persisted before terminal
settlement. Recovery of that fact fails the attempt without reading or submitting
again. HTTP/GraphQL status adds an optional reason without changing existing issue
enum values. Only the current send-rejection issue projects that reason; a
deliberate retry or another failure does not expose an old checkpoint reason.
The optional `send_refusal` detail adds a closed sender/recipient/message phase,
reply class, and the refused recipient's zero-based position in the frozen To,
Cc, then Bcc envelope. It contains no address or provider text. A recipient refusal
abandons the entire envelope before DATA, including any earlier accepted RCPTs.
The owner UI resolves the position against its existing message recipients.
Frozen aggregates and every recipient read sort each type by contact_id; the
(message_id, contact_id, recipient_type) primary key makes that order total.
There is no stored typed-entry order: recipients now display in deterministic
contact-id order instead of an arbitrary physical order. A checkpoint whose
revision differs from the current draft projects no recipient refusal detail.
A typed rejection happens before the fence, so no outcome was committed; the
engine never persists a new submission-outcome value that an older binary cannot read.
Only a current `send_rejected` issue projects the detail. Old checkpoints have none.

A queued send's server acceptance is distinct from SMTP acceptance. A client-side
stall timer never infers delivery uncertainty; only the server's actual unconfirmed
outcome may display that warning. Local account row-lock or command-lease contention
returns `AccountBusy`, not provider `Throttled`; the internal client preserves a
provider Retry-After header or body hint. Local draft retries start at five
seconds and double to a sixty-second ceiling across claims; a defaulted checkpoint
count survives worker restarts and clears on progress. Provider pacing remains
unchanged (generic provider/host limits keep a sixty-second floor). A local admission failure at Submit atomically resets
the Ready checkpoint and schedule processing/start markers under the command
lease before releasing for that short retry; only proven pre-IO failures may
clear those markers. The `email.mailbox.draft` span
records the stage, due-time lag, retry seconds and closed error kind.

Refusal and retry query plans were measured for the changed projections, recipient ordering, fenced reset and reused claim
locks with synthetic local data. The fixture is below production size; unchanged
attachment-side joins are not scale-seeded, so no production latency is claimed.

Legacy rows have an unknown reason. A permit wait that expires before inspecting
the prior durable submission remains a generic connectivity failure. SMTP attempt
and outcome span fields are written once at completion; stale-probe errors log at WARN. The current UI reads this detail
from its existing HTTP status query; existing GraphQL fragments stay unchanged.
Read-only reconciliation targets the requested draft and requires one exact
Message-ID header in Sent; substring search hits, duplicate IDs and a missing
Sent folder cannot establish delivery. Reconciliation never APPENDs evidence.
The engine
associates the remote Sent copy with the stable draft identity and preserves a
readable fallback until association succeeds. Bcc belongs in the SMTP envelope
and must not be exposed in delivered MIME.

The owner settings surface exposes sanitized endpoints, detected folder roles,
manual role overrides and exclusions. The
catalog retains up to 1,000 listed folders. Ordinary accounts monitor up to 200
eligible folders, prioritizing Inbox and routing roles. Settings
show the monitoring choice from the latest completed pass alongside the owner's
current exclusions. Changes
use optimistic revision checks. INBOX cannot be excluded or reassigned. Another
account's opaque folder identifier cannot be used as a routing destination.

The owner can also set a sender name, kept by the email domain in
`email_imap_link_state.sender_name` (not the engine). It is given at connect
(`displayName`, carried on the attempt until activation; a reconnect without one
keeps it) or edited through the partial settings PATCH, where folder fields
travel together and `displayName` is set by a string, cleared by `null` or a
blank string, and kept when absent. `SenderDisplayName` trims it, refuses
control and line-breaking characters and caps it at 100 characters. Sends and
the draft copy put it in `From: "Name" <address>` (`SendRequest::build_mime`
writes a quoted-string for printable ASCII and unquoted RFC 2047 encoded-words
otherwise); the engine still requires the From address to equal the login.

The web enrollment and settings dialogs propagate the user interaction's trace
through discovery, verification and folder configuration requests. Span
attributes use the opaque link ID when available. Server names, addresses, bodies and credentials stay
out of these spans.

## Configuration and operation

- `enable-imap-connections` is the single user-scoped rollout flag for the
  public offer, discovery, verification, connect and reconnect.
- Established synchronization and authorized sends, moves and deletes run
  independently of PostHog. Ownership, active/reauth state, generations,
  leases and explicit pause/disconnect/delete controls remain authoritative.
- `IMAP_CREDENTIAL_KMS_KEY_ID` (email-service Doppler config) names the
  credential key, `alias/imap-credentials-<stack>`, which the email-service
  Pulumi stack creates and grants only to the email service's task role. The
  API, pubsub workers and focus worker share that role, so the focus worker
  holds the grant too (only with the `imap-credentials-v1` encryption
  context); a role per process would narrow that. It is required:
  email_service does not start without it. Deploy order: apply the
  email-service Pulumi stack, which creates the key, before deploying any
  email service; Doppler `dev` and `prd` already name the aliases. Local stacks get
  `alias/macro-local-imap-credentials` from `xtask_local`.
- `IMAP_TEST_ENDPOINT_MAP` and `IMAP_TEST_TRUST_ROOT_PEM` support local verified
  TLS fixtures and are rejected outside `Environment::Local`.

Mail traffic leaves through the email service's own security groups, which
already allow all outbound traffic (993, 143, 465 and 587 included);
`egress_guard` still refuses private and metadata addresses at connect time. Mail
servers see the email service's shared NAT addresses: there are no dedicated
mail egress subnets, so provider IP reputation and any allowlisting are shared
with the rest of the email service.
The engine uses its own pool of at most ten lazily opened connections
(`application_name` `imap_engine`, 30-second statement timeout), separate from
the email service's pool, in each process that builds it. Building this change
does not provision or enable production.

| Process | Engine role | Engine pool | Shutdown |
| --- | --- | --- | --- |
| `email_service` API | verification, connect, settings and interactive reads and commands; no actors | up to 10 | background tracker, drained after the listener stops |
| `pubsub_workers` | scheduler, account actors, IDLE, ingestion and import reads, drafts and Submit | up to 10, one held by LISTEN once it serves an account | workers' tracker: draft unit drain 90 s, ECS stop timeout 120 s |

Each pubsub worker task owns at most `AccountCapacity` accounts (150), each
with one sync connection that IDLEs on Inbox; the API holds no account
connections.

[The protocol lab](../../docker/imap-lab/AGENTS.md) supplies independent Dovecot,
SMTP capture and optional Stalwart fixtures. The Rust engine tests exercise
protocol behavior; `email_e2e` exercises public authorization, durable workers,
projection and submission, with the engine in the email processes. The browser
IMAP profile exercises the existing Email and settings UI against the local
engine.

Mailbox projection refreshes mounted readers independently of notification
policy, before slower contact and indexing effects. Import completion is queued
once per generation with its durable completion marker, including empty
imports. Gateway failures retry the projection; clients coalesce refreshes and
catch up on reconnect.

Enrollment and password-free discovery use the existing validated Email/EmailStr
identity types. Discovery retains the submitted spelling and plus suffix through
catalog and XML username selection after a case-insensitive ownership check.
Enrollment uses the actor's existing canonical identity; catalog domain matching
is case-insensitive. HTTP
identities reject surrounding whitespace rather than implicitly trimming.
Provider usernames, SMTP envelopes and received MIME headers remain raw protocol
strings, including SMTPUTF8 addresses outside Macro's ASCII sign-in grammar.
Persisted protocol credentials are checked at the settings/discovery boundary.

IMAP correspondence uses the distinct `imap` contacts inbox list while preserving
legacy contact edges. Apply the additive list-key constraint migrations and update
every contacts worker and directory reader (including document_storage_service)
before publishing that queue value. The existing contacts
list-publication flag remains independent of IMAP enrollment and mailbox work.

Passive enrollment suggestions recognize hosted custom domains through bounded,
domain-only MX queries. This adapter has no HTTP/autoconfig client. Known Gmail
and Outlook domains steer to OAuth, known non-mailbox domains (Apple Private
Relay, Proton Mail) return `none`, and any other enabled verified domain with a
clean non-OAuth primary MX (or reserved test domain) offers `imap` so explicit
setup can run full discovery without leaking the address passively. DNS errors,
timeouts, busy slots, empty/Null MX, and ambiguous primary MX records fail
closed to `none`.

Admission reserves independent FIFO pools for user operations (16), live ingestion
(4), older-mail import (2) and synchronization (default 2). Worker composition
classifies stream providers, background settings scans and maintenance jobs by
the `OperationClass` its gateway passes on every call. API settings, user
commands, draft materialization and sends use the interactive class. Ownership
and both generation fences apply to every class.

Each account actor awaits one round before enqueuing another. Existing account
ownership/coverage remains unchanged. `SyncConcurrency` validates 1–16 at
construction; its typed code default stays at 2 for the existing task memory
budget. There is no new environment setting. An owner heartbeat renews every
60 seconds while queued or executing, and ownership is checked atomically again
after admission, before state loading or provider IO. A lost owner skips the round.

The 240-second cooperative work budget includes owner validation, state loading,
provider IO, merging and checkpointing after admission. It derives from the
five-minute command lease with 60 seconds reserved for fenced cleanup. Real
Postgres tests pin the command and owner lease durations. The expensive sync slot
is released before cleanup; release still uses the exact command lease fence.
Admission spans record class, queue depth, elapsed wait and final outcome,
including cancellation. Scheduler ticks emit aggregate saturation spans while
a class has queued work and no free permits, so monitoring does not wait for the long-lived wait span
to finish; completed waits of at least 30 seconds also warn.

Worst-case new-mail delay grows with accounts per replica multiplied by observed
round duration, divided by sync slots, plus provider/database overhead and retry
backoff. The queue does not promise constant latency as account count grows.
Increasing concurrency requires memory/round measurements; reducing account
coverage is not a substitute. The stacked H3 paging change reduces round duration
and permits durable progress for large initial imports.

Graceful shutdown cancels provider work, drains command cleanup and releases
the owner lease before a replacement starts. A crash cannot perform that cleanup:
its command and owner fences remain until their five- and six-minute expiries.
The real-Postgres restart regression cancels a stalled round and proves
a replacement reaches provider work without waiting for lease expiry.

Transient owner-heartbeat errors leave the current round running and retry at
the next heartbeat. Confirmed ownership loss cancels provider work cooperatively
and drains command-lease cleanup; acquisition completes before that cancellation
is observed so its returned lease can be released.

State hydration and its command claim share one transaction, committed before
provider IO. Loading cancellation rolls the claim back. A primary-key NOWAIT
non-key lock makes competing claims fail promptly without blocking first-owner
foreign-key checks. Statements have a 30-second deadline; full sync hydration's
idle backstop follows its 240-second admitted work budget, including CPU work.
The loading semaphore admits seven simultaneous loads from the production
pool's ten connections: the configuration listener holds one, and two remain
shared by heartbeats, saves and cleanup. Those two are not dedicated reservations.

Owner-renewal plans were measured for the heartbeat caller against synthetic large tables, including actual
renewal/takeover updates rather than empty matches.

Acquisition-lock plans were measured for existing and missing keys under fresh/stale statistics; the peer-lock
regression separately verifies NOWAIT and rollback with real concurrent transactions.

### Consistent reads during synchronization

Changes, Message, Organization, LiveOrganization, Attachment, Folders and RecentInbox use a
lease-free scoped snapshot. Scalar health and selected catalog/index rows share
one repeatable-read, read-only transaction, committed before lazy MIME/provider
IO. Reads therefore continue while synchronization holds its command lease.
Before returning any provider result the engine rechecks the loaded owner,
active link, reauth and both generations. Revision advances from concurrent sync
alone do not revoke a consistent read.

Organization returns cached metadata for catalog enumeration. Mailbox command
reconciliation uses LiveOrganization once per target immediately before Apply:
it refreshes one nonzero UID through the bounded command-session pool and returns
the live organization version without publishing an unfenced cache update. Apply
retains its independent live precondition check. A pending MOVE (a move reservation)
remains retryable until sync resolves it. The `imap.organization.read` span records
`organization.live_snapshot_calls`; its fetch child measures the extra provider read.

Read snapshots carry no command lease. Persistence, renewal and release reject
that capability; only mutating operations obtain a lease. Draft access remains
leased because recovery may reconcile a previously uncertain submission.
Real-Postgres tests cover a writer commit between scalar/row reads and a blocked
MIME fetch with the sole database connection available to other work.

Scoped-read plans were measured for the indexed binding/owner lookup for both snapshot and post-IO validation.

Per endpoint/login and replica, at most three pooled command sessions may be
in flight, shared across links and reconnect generations. Reusable sockets stay
link/generation-fenced; another scope's idle sockets are closed before a new
dial. Idle retention is 64 sockets in total and 16 per host, so idle sockets
cannot hold a host's connection budget. Saturation returns AccountBusy
promptly. Eligible reads and pre-write Apply operations retry once after one
second with their global slot and snapshot already released; continued contention
then surfaces as a local busy failure.
This keeps a slow account's waiters from occupying user slots for other accounts.

Sync scan, IDLE setup and Sent reconciliation use independent fresh sessions;
Sent work is serialized by its existing command lease. These paths do not wait
for body-read permits. This is not a distributed connection quota: command
totals grow across replicas, and independent owner/Sent work adds sockets;
owner leases bound actor sockets only. Read snapshots use local 30-second
statement and 10-second idle deadlines; post-IO validation shares the loading
gate. Operation access classification is exhaustive.

Before arming IDLE, the actor reads its committed catalog state without holding
an account command lease or database connection across provider IO. The transport
compares SELECT's UIDVALIDITY, UIDNEXT, message count and CONDSTORE watermark with
that physical folder baseline. Gmail watches compare the All Mail feed rather
than its filtered derived-feed counts. Excluded folders do not repeatedly compare
a deliberately stale snapshot. A changed status returns immediately for a new
sync. Unsolicited changes received before the IDLE continuation are consumed too,
closing both delivery windows around IDLE setup.

Only Inbox is watched with IDLE; there is no other watched folder. Planned IDLE
renewals re-arm the cheap SELECT/watch without a scan. An IDLE change wakes only
the Inbox pass (Gmail: All Mail). Configuration wakes,
manual sync and a five-minute timer run a STATUS pass over every scanned folder;
each folder's own jittered full-scan timer decides whether it is also compared in
full. Host interval learning observes only completed IDLE intervals and
disconnects after the server arms IDLE. Connection setup failures leave it
unchanged. Three completed intervals can relax a learned short interval. Without IDLE, SELECT comparison runs every thirty seconds
and uses HIGHESTMODSEQ when CONDSTORE is advertised. Without CONDSTORE, remote
read/unread and flagged changes wait for that folder's full scan, 24 to 36 minutes
after the last one; new mail and expunges are still seen through UIDNEXT and counts.

Each replica owns at most 150 actors and admits at most 25 new actors per
thirty-second scheduler tick, retaining its already-owned bindings. Per-host
watch admission is separately capped at 150 of the connector's 200 sockets,
leaving 50 available to commands and verification. A watch without a slot uses the cheap SELECT comparison every thirty seconds and
retries IDLE admission next round; new mail can take up to thirty seconds under
host saturation. Poll sockets close before the wait and do not occupy the
reserve as idle cached connections. These limits are local to each replica.

An actor's initial round still performs a full scan after a process restart.
New-actor admission paces that wave; avoiding or spreading it further remains
follow-up `mac-lcie`.

An absent or refused physical baseline returns BaselineUnavailable. Recovery
scans back off from thirty seconds, doubling to thirty minutes. That wait is
covered by the owner heartbeat and holds no command lease, so submissions and
mailbox actions remain admitted. A process restart resets this in-memory ladder;
a valid baseline resets it immediately.

The watch interval is an absolute deadline, independent of server keepalives.
A planned deadline completes DONE and LOGOUT and returns WaitOutcome::Restarted;
it is not false connection-drop evidence or failure backoff. Actual changes
return WaitOutcome::Changed. The separate 300-second outer timeout remains a
backstop for stalled protocol IO. The imap.idle.wait span records the closed
outcome and whether a change was detected while arming, without folder names.


### Busy admission and deterministic content limits

Only AccountBusy permits the bounded one-second retry outside global admission.
Other throttles and unsupported content never enter that retry. Apply can retry
only before its first provider mutation; any busy follow-up after that point
returns unavailability for reconciliation, without replaying the action. Submit
is excluded. The email gateway maps AccountBusy to a local refusal with a
five-second retry, without provider cooldown.

MessageTooLarge is a separate permanent content failure,
matching the existing 25 MiB full-source limit. Known oversized sources are
rejected from indexed RFC822.SIZE before any download; actual response length
is checked too. RecentInbox budgets the aggregate base64 bodies to the
encoded size of one maximum-size source. Known sizes skip bodies that cannot
fit, and actual sizes are charged after each read and deferred retry.
Successful bodies remain complete.

Organization-write ports distinguish NotStarted admission refusal from Uncertain
provider work. Only the former can expose retryable AccountBusy. A recent-inbox
batch retains completed bodies and retries only deferred items once after
releasing global admission; a still-all-busy batch reports a busy failure rather
than an empty success. Public source/attachment failures preserve ContentTooLarge
as HTTP413 with code message_too_large; the web client presents fixed size-limit
copy and one capped Retry-After retry for ordinary email mutations, never sends.

Loading spans record selected row count and encoded component bytes, reusing
checkpoint serialization rather than serializing the rows again. These bytes
measure loaded metadata, not network transfer. Closed acquisition outcomes
separate lock contention, an existing lease, a stale fence, statement timeout,
idle timeout and other unavailability; database text and row content are omitted.

### Per-command transport accounting

The stream meters bytes per explicitly armed protocol response, rather than
closing a healthy pooled connection after 512 MiB of lifetime reads. IMAP
commands declare a 16 MiB metadata, 4 MiB catalog, or 26 MiB full-source/header-batch budget;
SMTP framing arms a 4 MiB reply budget. IDLE and plaintext STARTTLS boundaries
are explicit too. No credentials or outgoing command payloads are inspected.
The 25 MiB literal and 32 MiB line guards remain independent. Source spans
record response bytes and lifetime connection read bytes as counts only.

A synthetic TLS regression reads thirty 20 MiB sources over one pooled socket;
separate stream tests reject a single oversized response, literal, or line.
Lifetime accounting is not a daily transfer budget or recent-first backfill.

### Incremental folder synchronization

Synchronization is a port of EmailEngine 2.89.0's per-folder state machine
([provenance](../../crates/email/imap_engine/PROVENANCE.md)). `core/src/sync_core` is pure:
`precheck` (syncOnce) decides from STATUS whether to SELECT, `plan` (onOpen) picks
Skip, NewOnly, ChangedSince, FullScan, Resume or Rebuild from SELECT's counters,
`get_fetch_range` sizes UID windows, and `reconcile_page` (syncFetchedChunk,
gapDeletions, expungeTrailing) compares one page with the same UID range of the
index. `service/folder_sync.rs` is the driver, split by responsibility under
`service/folder_sync/` (catalog, maintenance, folder, scan, headers, arrivals,
departures, changes, gmail_feeds, page_write), over two ports: `FolderReader`
(STATUS, SELECT, UID FETCH, implemented by `outbound/src/protocol/folder_reader.rs`)
and `FolderIndex` (range reads and fenced page writes, implemented by
`outbound/src/postgres/folder_index.rs`).

| Case | IMAP commands |
| --- | --- |
| Unchanged folder | one STATUS, no SELECT |
| New mail only | SELECT, bounded `UID FETCH <stored UIDNEXT>:<UIDNEXT-1>` windows with headers (more than 50 new UIDs: metadata, then header sub-batches of at most 1,000) |
| CONDSTORE change | SELECT, one `UID FETCH 1:<UIDNEXT-1> (...) (CHANGEDSINCE n)`; past the budget, the rest as bounded `CHANGEDSINCE n` windows in later rounds |
| Owed repair (stale flags, pending or unreadable headers) | SELECT, a UID-set FETCH of just those UIDs |
| Expunge, first sync, or full-scan timer | SELECT, UID windows of about 1,000 messages, header batches for unknown UIDs |
| UIDVALIDITY change | that folder only: the old incarnation is queued for retirement and hidden from readers, then a full scan re-links its messages by fingerprint |

Counters are checkpointed in `imap_folder_state` as SELECT reported them, never
as the pass ends, and a full scan stops at SELECT's UIDNEXT-1, so anything that
arrives or changes during a pass is detected by the next one. A window is sized
for about 1,000 rows and holds at most 2,000 (`WINDOW_ROW_LIMIT`) on either side:
a server window past the limit is abandoned on a fresh session and narrowed to the
rows already seen. Partial-sync FETCHes stream in 500-row chunks with a per-chunk
response limit. Every page commits under the lease, revision and generation fence
with its journal entries and the account's wake intent (`notification_pending`),
so an interrupted pass keeps its progress and its notification. A folder may spend
64 units of work (windows, abandoned window attempts, CHANGEDSINCE chunks, repair
batches) and a pass the round budget less a minute, and bounded work starts only
with 16 MiB of the session's transfer allowance left. Past any of them the plan's
position, its kind and the SELECT counters it started from are stored in
`imap_folder_state` with the selected UIDVALIDITY, the pass yields, and the actor
runs the next round at once; the next SELECT of the same epoch resumes as the same
plan, and a different epoch is a rebuild. Folders not attempted for ten minutes run
first, then deletion-showing ones, then the least recently attempted; the attempt
is stored before SELECT.
Stored rows in a completed window the server no longer returns are vanished; a row
without FLAGS is marked stale and refetched; a row without a UID disables deletions
for its window and owes the folder a full rescan.
Only UIDs are used, never sequence numbers. The full-scan timer is
`FULL_SYNC_DELAY` (30 minutes) spread ±20 % per folder.

No folder size aborts a folder or the account, and there is no folder UID cap or
retained-bytes cap. Per-response limits stay: a header batch whose response is too
large is halved on a fresh socket, and a single header over 25 MiB, or one the
server returns incomplete or unparsable, becomes an unreadable location. It is
counted on the folder span and in account health (`unreadableMessages` on the
engine notification) and retried by a repair ten minutes later (`unreadable_due`,
set when the row is written). Pending headers and stale flags set `repair_due` and
retry the next pass; a UID a header reply omitted is checked with a metadata FETCH
and dropped when expunged. STATUS honours both due times, so an unchanged
HIGHESTMODSEQ cannot strand them. Repairs read due rows from a UID cursor stored
across rounds, so rows that stay owed never hide later ones, and rows still owed
after a whole round wait a poll interval. Exact-UID FETCHes (header batches,
their halves, a lone UID's metadata, presence and flag refetches) go out one
command per attempt from their own budget, each granted and charged before it is
sent and only with room in the session allowance for its worst-case response.
Every read stops at the pass deadline; a CHANGEDSINCE stream stores its windowed
restart before it is sent, and a narrowed window keeps its end across rounds.
STATUS goes to the least recently checked folders first and takes at most half
the pass; one the slice cut off goes first next pass with its full 30 seconds, and
after a failed one the folders already checked run on a fresh session.

A replaced epoch, removed folder or rebuilt Gmail label feed is queued in
`imap_location_retirements` in the transaction that replaces it, and readers
(Changes, recent and point reads, live checks) ignore rows of a replaced or queued
incarnation at once. Every folder persists the mailbox its rows' UIDs came from
(All Mail for a label feed); when the path a catalog change would publish leaves
that mailbox while rows exist, or a feed's label changes, the folder is rebuilt: a
new projection generation outdates its cursors, its old rows are deleted by
maintenance, its scan state is cleared, and its scan or backfill starts once they
are gone, with the reset and the progress committed together. Excluding or
disabling a folder alone never retires its rows: it keeps reading the mailbox they
came from while that mailbox is listed.
Tracked Gmail-over-IMAP follow-ups are listed in the engine's `PROVENANCE.md`. Maintenance drains
the queue in batches of 1,000 UIDs from the job's stored `after_uid`, expires pending vanishes and move reservations, and
deletes the messages left without a location or reservation; every mutating round
is fenced, and it runs before the provider is opened (so a failing login or LIST
cannot postpone it) and after folder work. Identity, membership and feed decisions
read exact keys; capped sets only feed fingerprint heuristics. A move reservation
is claimed only by an arrival in its destination folder. Sync loads folders and accepted drafts with
post-send effects pending (Message-IDs only); Sent copies are matched to drafts by
Message-ID lookup, and flag changes read and write message metadata without the
stored headers. Each pass still shares a
512 MiB application-byte allowance across replacement sockets; exhausting it ends
the pass with its committed pages kept, and the next round continues.

Each folder pass is an `imap.sync.folder` span with `folder.decision`
(skip/new_only/changedsince/full_scan/resume/rebuild), `folder.reason` and counts of
rows fetched, fresh, changed, vanished, relinked, unreadable, pending, windows,
overflows and the outcome (complete/yielded); a STATUS skip records its own folder
span with `folder.decision=skip`. The pass
span `imap.sync.pass` records the scope, folders checked and selected, expired
pending vanishes and the unreadable total. QRESYNC/VANISHED, LIST-STATUS, NOTIFY
and recent-first backfill are follow-ups.

### Saved credential recovery

IncorrectKey, missing/disabled keys, service/policy failures and decrypted documents
that cannot be parsed remain transient. This includes key/alias configuration
mistakes and rollback to a binary that does not understand a newer document.
InvalidCiphertext qualifies as `credentials_unreadable` only if this process has
recently decrypted this binding with the identical context and a known-good
ciphertext still decrypts through the current configured key.
The cached proof contains ciphertext only, never plaintext, and is bounded to
2048 accounts with a ten-minute lifetime.

A process-local fleet guard counts distinct successfully decrypted permanent accounts in that window (verification-only ids are excluded) and permits
parking only at or below five percent verified unreadable. Replicas observing
fewer than twenty accounts never auto-park; the owner's **Reconnect**
action remains available. A damaged credential must qualify repeatedly across
thirty seconds before parking. Cold starts, an expired proof, a failed canary,
or an active fleet guard retain ordinary backoff. Never mass-reconnect accounts
in response to a KMS configuration incident.

The existing `needs_reauth` lifecycle gate requires reconnect; the optional mailbox
issue explains why. Unreadable saved credentials never set `credentials_rejected`,
which remains reserved for provider authentication refusals, and do not stamp
the provider-refusal timestamp. Pending fenced health callbacks survive restarts:
the scheduler admits parked pending bindings, the actor delivers before decrypt
or provider work, and completed parking is excluded. Verified reconnect preserves
the link, advances generations and clears the old issue/deadline.

Decrypt spans contain only `available`, `unreadable` or `unavailable` outcomes.
Each bounded `imap.credentials.classification` span is one counter sample;
`monitors/imap-credentials.ts` declares unreadable/fleet-guard SpansMetrics,
a dashboard, and non-paging spike/guard monitors. No mailbox/key/context dimensions
are exported. These definitions are code only and require a separately approved
deployment. On a spike, check KMS availability, alias/ARN and context/configuration
changes before recommending reconnect; never replay user credentials.

The changed reconnect-health and scheduler queries have measured plans on
110,000 synthetic links/accounts and 22,000 live owners.

## Rollout and rollback floor

The IMAP rollout baseline (`feat(email): IMAP rollout baseline for links and
lifecycle effects of unknown providers`, merged to main first) is the floor
every binary that reads shared email rows must run before the first IMAP link
exists, and the lowest code any service may roll back to while IMAP rows exist.
In those binaries, queries that pick among or sweep across a user's links read
only providers they decode, the lifecycle claim leases only effect kinds it
understands, and a mailbox delete waits for any pending effect of a kind it
does not know. Deploy order:

1. Merge and deploy the baseline everywhere: email_service API and pubsub
   workers, the email refresh Lambda, document storage (DSS), calendar_service,
   contacts_service and agent_harness.
2. Deploy this stack. Its own link queries read `GMAIL`, `OUTLOOK` and `IMAP`
   (calendar reads stay on Gmail and Outlook: an IMAP inbox has no calendar) and
   its lifecycle claim knows `disconnect_imap`, so a later provider or effect
   kind meets the same guard.
3. Offer IMAP enrollment only after step 2 runs everywhere.

Mailbox work a binary cannot decode is deferred unchanged rather than
quarantined, and projection per-entity FIFO holds only once every worker runs
the new claim (see the
[mailbox worker architecture](email-backend.md#imap-integration)). The engine
requires `IMAP_CREDENTIAL_KMS_KEY_ID` at startup, but validates the key only
when IMAP is used: a wrong alias or KMS outage fails IMAP work, not the deploy.

## Legacy mailbox-work provider routing

Work provider columns use constant Outlook defaults without rewriting existing
heaps. Streams were Outlook-only; legacy reconciliation can include Gmail
cleanup. Derivation triggers read each immutable link's provider for old and new
inserts; link-id foreign keys retain ownership. Reconciliation claims relabel
at most 64 mismatches in their due window and return maintenance progress. This
also handles rows that become due later, so no repair job, dedicated connection
or completion marker is needed. A corrupt wrong-provider stream is parked
without changing routing; the trigger and provider immutability exclude this
state from normal writes. Recovery can re-park unsupported corruption once per
five-minute wrap without adding another index.

Older draft rows may have no provider. Real draft and schedule writes route
each affected draft in the same transaction. When an existing schedule comes
due, its scheduled-queue wake can also route the draft. The mailbox worker
retains the delivery lease and submits the message. The bounded legacy claim
window routes untouched rows and blocks quiet synced drafts without a live
schedule after their first evaluation.
Draft and command windows take a shared parent lock only when parking.
They skip a parent already locked by activation. The mutation claim deadline
leaves margin under the five-second timeout used by parent writers.

The [routing runbook](../runbooks/email-provider-routing.md) records one-time
transition costs and the preserved preview's migration-history limitation.

## Host catch-up after restart

A committed pass persists a pending host hint before delivery. A separate
account task retries one bounded delivery at a time with five-second exponential
backoff capped at sixty seconds, independently of provider scans and IDLE. The
in-process notifier commits the hint through the email domain's
`ImapNotificationService`; delivery retains no command lease. An ACK clears the
pending bit only under the original binding and observed state revision; a newer
snapshot keeps its hint. A successful ACK is remembered while local contention
prevents its fenced clear, avoiding repeated deliveries for that revision.
The earliest pending time persists in the small account JSON state, so a new actor
does not reset the alert age. Legacy rows without it use the current actor's age
until the next durable change. Routine ownership loss stops delivery cleanly.
Shutdown drains the bounded callback and fenced save. Hint retries read
only the account scalars and check the owner lease without extending it.

Notifications carry an optional engine revision. The host records the last health
revision under its sync and grant generations and ignores reordered older health
while retaining the stream wake. Old unversioned senders remain accepted for a
mixed rollout or rollback; generation changes begin a new revision scope.

Only the email pubsub worker requests startup catch-up. A global database lease
and saved UUID cursor serialize fleet recovery, coalescing worker boots for five
minutes. Each page examines at most sixteen streams, including up to eight due
deferred ids. Locked or failed rows enter a bounded-backoff queue; deleted and
ineligible ids are retired. The steady-state thirty-second cycle uses a partial
index of unconsumed notification revisions, so an idle cycle does not scan every
account. Completed or contended cycles sleep for the same thirty-second interval.
Catch-up shares the existing worker pool with normal sync. Each call
acquires within five seconds and uses transaction-local statement and lock
limits: fifteen seconds per statement, one second per wake statement and one
second for lock waits. List reads commit before individual wake transactions;
no provider I/O occurs in a page, and the next provider sees the pool defaults.

The engine pool is lazy, has no idle minimum and is capped at ten connections,
including LISTEN. Its idle timeout is one third of the thirty-second scheduler interval,
so an empty replica releases its poll connection between rounds. LISTEN starts
on the first non-empty binding result and is retained thereafter. First
enrollment is discovered by the scheduler poll even before the listener exists.

### Database connection budget

Catch-up, connection recovery, mailbox claims and SMTP use clones of their
service's existing pool. Catch-up adds no pool to a worker replica. Pool limits
from the repository configuration are:

| Pool | Local min/max | Dev min/max | Production min/max per replica | Production replicas | Production ceiling |
| --- | --- | --- | --- | --- | --- |
| Email API | 1/10 | 1/10 | 3/20 | 3 desired, up to 10 | 60 desired, 200 maximum |
| Pubsub worker shared | 1/10 | 1/10 | 3/15 | 8 | 120 |
| Pubsub worker backfill | 1/50 | 1/30 | 3/25 | 8 | 200 |
| IMAP engine in the API, including LISTEN | 0/10 | 0/10 | 0/10 | 3 desired, up to 10 | 30 desired, 100 maximum |
| IMAP engine in the pubsub workers | 0/10 | 0/10 | 0/10 | 8 | 80 |
| Focus worker (no engine) | 1/5 | 1/5 | 1/5 | 1 | 5 |

Each API and pubsub process runs its own engine on its own pool. The API and
worker pools connect eagerly and retain their existing SQLx defaults
(600-second idle timeout and 1,800-second maximum lifetime). The engine connects
lazily with a ten-second idle timeout. The email-service subtotal is
3 × 30 + 8 × 50 = 490 connections at desired replicas, or 10 × 30 + 8 × 50 = 700
at the API scaling maximum (110 and 180 more than before the engine moved in
process), plus 5 for the focus worker. A rolling deploy runs old and new tasks
together: with both revisions at their maximum, these pools can reach 1,400.
Other Macro services use the same database and are outside this subtotal.

Claims capture the current notification revision. Successful commits and local
error releases cannot consume a newer wake. Startup catch-up always bumps the
revision, including when a lease is already in flight; steady-state catch-up
leaves already-due work in its existing queue position without another write.
A provider retry floor is separate: every claim enforces it, so even an older
writer moving the due timestamp cannot shorten it. The claim that honors an
expired floor consumes it. Import pacing remains separate and unchanged.

Resync returns the latest future Inbox/catalog deadline in its typed response; Mail
settings says “Paused by your provider until …” instead of claiming work started.
A verified reconnect carries the latest persisted future floor into the new
generation's catalog. A changed password clears credential/size health without
cancelling provider pacing. Provider deadlines are recorded on resync/activation
spans as Unix milliseconds. Missing-mailbox probe delays remain local backoff,
not a provider rate limit.

The `imap.host_notification.flush` span reports attempt count, pending age and
closed outcomes. `email.imap.catch_up` reports scanned, woken, deferred and failed
counts plus deferred age and attempts. Code-only non-paging monitors flag pending
callbacks or deferred work older than five minutes. Inspect callback status,
worker availability, the singleton cursor and deferred counts; never clear
cursors, provider floors or pending hints to silence an alert. Callback failure
does not stop engine ingestion; catch-up recovers host projection without relying
on another provider change.

A reconnect racing a stale-generation provider release can miss that newly
recorded floor and cause one early retry against the provider limit. No mail is
lost or duplicated. Serialized handoff is tracked in `mac-zn2o`.

Restart catch-up evidence covers 36 statements and 1,488 plan executions, with custom/generic plans and
fresh/stale statistics on 100,000 synthetic links and about one million streams.
It includes the production-major PostgreSQL 14 migration rehearsal on one million
links and five million streams: constant defaults did not rewrite the heaps;
concurrent index builds allowed writes. Waiting metadata DDL can queue new reads
until its five-second lock timeout, even before obtaining its exclusive lock.
These are local measurements, not production timing claims. Inherited wide-link
claim fallback and reimport costs are compared with the previous head in the
report; the new floor lookup uses a bounded full-key lateral join.

Unchanged passes cost one STATUS per folder and write nothing. Baseline-only
changes (such as UIDNEXT and MODSEQ) are checkpointed without a callback; folder
catalog, journal and health changes still publish. Quiet passes continue Sent
reconciliation. Earlier pending hints retain
their revision and age and are delivered by the independent retry worker with
its existing backoff, rather than retried early by a quiet walk.

## Protocol lab

`docker/imap-lab` runs real Dovecot IMAP and submission, Mailpit capture and an
optional Stalwart server for the engine's protocol tests. After preparing the
CA, `python3 docker/imap-lab/stalwart.py` starts the pinned Stalwart profile and
configures its local domain, TLS certificate and two disposable mailboxes
through its JMAP configuration API. IMAPS is on loopback 17993, SMTPS on 17465
and the configuration API on 17880. Use hostname `maillab.example.net` with the
generated CA for TLS verification. The test users `stalwart-alice@example.net`
and `stalwart-bob@example.net` use `lab-mail-pass`; these are synthetic local
fixtures. No ACME or public DNS changes are requested. Configuration and mail
persist in task-owned volumes; rerunning setup preserves them.

## Host integration

- **email_service.** `api/imap.rs` serves connection suggestion, discovery and
  IMAP linking under `/email/links`; `outbound/imap_connection.rs` stores
  retry-safe promotion attempts and commits each nonce claim before the engine
  call. `outbound/email_api/imap.rs` implements the mailbox, command,
  attachment and draft ports over the engine's typed ports, passing its
  `OperationClass` on every call. `composition/imap.rs` builds one engine per
  process on its own small pool and injects `ImapProviderHints`;
  `pubsub_workers` runs it (`ImapRuntime::run`) on the workers' tracker and
  shutdown, the API only calls it. `outbound/imap_notifier.rs` hands durable
  hints to `ImapNotificationService` and acknowledges only what committed.
  `shutdown.rs` derives every pubsub drain from the 120 s ECS stop timeout
  (SMTP < draft unit < worker drain, then the broker drain). Startup needs
  `IMAP_CREDENTIAL_KMS_KEY_ID`. Only a typed engine `SendUnavailable` proves no
  message was submitted; Submit is idempotent, so a delivery left Submitting,
  or answered `ShuttingDown` or `Conflict`, is submitted again and the engine
  returns any outcome it committed. Never infer non-delivery from a missing
  Sent copy or a remote draft.
- **models_email.** `UserProvider` includes IMAP; `uses_mailbox_framework`
  separates durable organization and draft work from Gmail's queue operations.
  `SendRejectionReason` is the shared closed non-submission fact, independent
  of provider adapters. `SubmissionRefusal` carries a closed command phase,
  reply class and optional recipient position in the frozen To/Cc/Bcc order.
  `MailboxIssue` is sync health independent of authentication, with a generic
  unknown fallback at deployed boundaries; API links expose it without widening
  the database row. Recent-mail responses keep healthy messages and a typed
  `unreadable_mailboxes` list that older responses default to empty.
- **Email stores (`email_links`, `email_contacts`, `email_messages`).** All
  three provider variants decode explicitly. Inbox details carry the nullable
  `mailbox_issue` and the `unreadable_messages` count, left-joined from
  `email_imap_link_state` (no row reads as no issue and zero). Recipient reads
  order by message, `recipient_type` and `contact_id`, matching the frozen
  draft aggregates that SMTP refusal positions rely on.
- **contacts and GraphQL.** Contact lists include `imap`; apply the additive
  IMAP inbox-list constraint migration and update every contacts reader
  (including document storage) before IMAP list-aware producers run.
  `GraphqlEmailProvider` includes IMAP, and `send_refusal` exposes phase, class
  and recipient position; regenerate SDL when extending it and keep older
  operation queries valid.
- **email_api_client.** `SendRejected` means definite non-submission, including
  a typed connection failure before any message-body byte; never derive it from
  a generic outage, timeout, malformed success or a negative reply after DATA.
  `SendRequest::build_mime` accepts bracketed or bare reply and reference IDs
  and keeps the outgoing Message-ID bare. `ContentTooLarge` stays distinct from
  transient faults and is a coded 413 at public download boundaries.
- **agent_correlation.** Agent programs may not enroll IMAP or run explicit
  discovery, which send credentials or the address to remote servers; owner
  folder preferences and internal sync wakeups remain nonsending operations.
- **Schema.** The IMAP migrations add the `IMAP` provider value in its own file
  (so later files can use it), then the engine's tables and the shared queue
  columns, then concurrent indexes, each in its own file. Contact-list paging
  uses `contact_inbox_members_imap_idx` for IMAP member pages.

## Web enrollment

- Keep inbox connection flows under stable Home, Mail or app hosts, so loading
  and refetching preserve their dialogs; swap the chooser for the IMAP form
  once the form is ready. `EmailList` owns the connect flow and passes its
  callback to `components/EmailEmptyState.tsx`, which uses the authenticated
  inbox suggestion and the shared picker in `@core/email-link`; IMAP opens the
  credential form directly, with the same validation on desktop and phone.
- A new connection starts with an editable address (the sign-in address
  unless it is connected) and discovers settings for it, again whenever it
  changes; a reconnect loads the bound link and keeps its address read-only.
  The typed address is the OAuth hint.
- Keep credentials in the capture-excluded form and clear them after attempts.
  Preserve confirmed endpoints and match generated refusal codes for retry
  guidance.
- Use the server's effective folder roles throughout settings, and keep server
  Drafts out of sync controls and unsynced-folder counts.
- Replay only fixed-state or deduplicated mutations, and show a delivery
  warning only when the service reports an unconfirmed send.
- Phone layout from this work: actions that must stay in reach live in pinned
  chrome outside `MobileDrawer.ScrollBody` (`Dialog.Footer`, a popover split's
  `drawerHeader`, `fillDrawer` for content that fills a sheet), and touch
  replies and forwards use the full-screen composer with the shared header
  actions. See the [email walkthrough](../agent-guide/email.md) for browser
  checks.

## End-to-end tests

Real IMAP scenarios in `crates/testing/email_e2e` set `StackOptions { imap: true, .. }`.
Prepare and start `docker/imap-lab` first; `email_service` and `pubsub_workers`
run the engine in process with the lab's endpoints, trust root and KMS.
`Stack::stop_workers` kills the engine with the workers, and
`Stack::route_worker_submission` points the next workers' SMTP at a listener
the scenario owns. `user.link_imap()` signs a synthetic personal session for
the connection API and returns the link UUID; `user.submit_imap_connection()`
exercises a specific settings payload or a typed refusal with the same
session. `stack.imap_lab()` controls Dovecot through an independent Python IMAP
client and reads Mailpit; it never uses the engine's index as its provider
oracle. Each unique user has a separate real mailbox, and the existing
`Provider` helpers stay specific to the Gmail and Outlook emulators. Run
`cargo test -p email_e2e --test imap` with the lab running.

## Engine invariants

The rules below were the engine's agent guide; `crates/email/imap_engine/AGENTS.md`
keeps only the gotchas most likely to be broken. Read this section before
changing sync claims, budgets, IDLE, moves, submission or Sent-copy handling.
[Upstream provenance](../../crates/email/imap_engine/PROVENANCE.md) records the port
source.

### Checks and test fixtures
- SMTP reconnect tests generate ephemeral TLS identities with OpenSSL from the dev shell/CI.
- `cargo test -p 'imap_engine_*'` with SQLX_OFFLINE unset and a migrated local database.
- `cargo check -p 'imap_engine_*'`.
- Run `cargo test -p imap_engine_outbound real_tls_incremental_sync -- --ignored --nocapture`
  for scale evidence against the docker/imap-lab Dovecot server. Each test seeds a new
  unique 1,000/100,000/300,000-message mailbox with MULTIAPPEND, preserves it, and
  reports per-pass time, IMAP round trips and peak RSS for the initial, unchanged,
  one-flag and one-expunge passes through the real driver and PostgreSQL index.
- `crates/email/imap_engine/core/src/bounce/corpus.rs` exercises synthetic DSN, complaint and automated-reply MIME
  shapes offline. The per-host IDLE and folder-health tests run in the same crate.
- Read the [port coverage ledger](../design/imap-smtp-port-ledger.md) when
  comparing an upstream behavior or changing a recorded compatibility assumption.

### Invariants
- Retain the original IMAP wire path for commands. The localized role resolver decodes
  modified UTF-7 for display and ranks explicit SPECIAL-USE flags above detected names.
- Fence the Inbox watch, exclusions, role updates and server information to the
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
  `crates/email/imap_engine/core/src/service/test/folder_sync/address_space.rs` covers catalog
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
- Tags are user keywords only (`is_user_keyword`): `\\` system flags and `$`
  keywords (RFC 5788 `$Forwarded`, `$Junk`, `$MDNSent`, Apple `$MailFlagBit*`,
  Fastmail `$X-ME-*`, `$HasAttachment`, Thunderbird `$label1`) stay flags. A tag
  edit sends +FLAGS/-FLAGS deltas of user keywords, or a guarded FLAGS
  replacement that carries the server's system flags and `$` keywords back, and
  drops `$` names it is given. Gmail labels keep their own rules, `$` or not.
  Each IMAP folder-catalog pass removes `$` tags an older build imported (local
  rows only, batched, skipped for Gmail servers).
- Pass committed physical folder state into every IDLE watch. Compare SELECT's
  UIDVALIDITY, UIDNEXT, EXISTS and CONDSTORE watermark; consume unsolicited changes
  queued before the IDLE continuation. Use an absolute deadline independent of
  keepalives. Learn only from a completed IDLE interval or a disconnect
  after the server arms IDLE.
  Re-arm quiet watches without a scan. An IDLE or watch change runs only that folder's
  pass; a five-minute STATUS pass and each folder's jittered full-scan timer cover the rest. See the [watch cadence and fallback trade-offs](#mail-transport-and-state).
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
  See the [engine architecture](#mail-transport-and-state) for
  admission, response budgets, credential recovery and verification quotas.
