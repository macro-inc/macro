# CRM email contribution

CRM access and email contribution are separate permissions. Existing and new
members start with CRM access. Admins and owners can deny or restore a plain
member in Team > Members, in CRM settings' Who can use CRM, or through the API;
admins and owners always retain access. A member
can use company and contact records without contributing a mailbox. Optional CRM product surfaces retain their own rollout gates.
Existing record hiding remains a separate admin action; blocking email never
hides or deletes a company or contact.

## Member access

Preference changes are rollout-gated by `enable-crm-member-access-changes`,
evaluated for service context `team-crm-member-access`. The admin switch uses
the same remote key and stays hidden until enabled. It starts off: missing
configuration, missing/disabled flags, or evaluation failure returns 503 without
updating the team. Enable it only after every old membership-removal writer has
drained and all access consumers are upgraded. Older removal compensation omits
the preference and would restore the default. Existing denial enforcement never
depends on this flag. Before rollback, disable writes and drain already-admitted
preference changes, including those waiting for database locks. Previously denied
memberships still require a compatibility decision before introducing older
writers or access consumers; disabling writes does not erase them.

`team_user.crm_access` defaults to true. Effective access is that flag or an
admin/owner role. Only a current admin/owner may change it; the mutation locks
both membership rows and rejects denying an admin/owner or self-restoration by
a denied member. Changing this flag never changes mailbox consent or exclusions.
A denied member can still manage their contribution consent and list, set or
clear their own thread exceptions. The thread-exclusion rollout gate still
applies; CRM viewing permission is not required for these contribution controls.

Fresh primary-backed checks protect records, lists, batched record previews, CRM email/activity scope,
search, references, discussion access, and the CRM-derived grant to other
mailboxes' threads. Normal mailbox ownership and independent sharing grants
remain valid. A team-shared pipeline no longer grants access; an individual or
channel grant still can. Such a pipeline exposes its own fields, row values,
and opaque company/contact references. CRM names, domains, email addresses, and
record details resolve only with separate record access. Text copied into a
pipeline cell remains pipeline content and may itself identify a record.

`GET /crm/member-access` reads current authority without caching, returning
`team_id`, `allowed`, and, when `allowed` is true, the member's monotonic
`visibility_revision`: the team's from `team_crm_settings`, less the advances the
member made (`team_user.crm_own_visibility_advances`), so a member's own change
never retires their own cache (`null` when denied or teamless so denied members
cannot observe teammates making records private). Storage sends no CRM access
headers. It still accepts the `x-macro-crm-access-signal` request header that
app bundles from before the plain access query send, and ignores it, so their
browser preflights keep passing.

The web client reads `/crm/member-access` as one ordinary query per signed-in
account, and nothing else waits for it. Older clients that still opt in get no
hint, so they read that endpoint only at sign-in, on focus, on reconnect and
after a refused CRM read, as they did when a hint was missing; server
authorization never depended on it.

One owner-issued generation fences all response content. Requests and
subscription sources retain the generation captured before dispatch. Only an
account change retires them: older reads and frames are then discarded and
active queries refetch. Writes compare the same generation under the shared native owner lock
or browser worker. There are no CRM admission classifiers or ownership witnesses
on these paths. The existing account fence remains independent.

Startup renders without waiting for the local store. Initialization keeps the
host's phase deadlines and classified failure handling, so a slow asset load or
retry cannot become a permanent queue failure through a separate owner timer.
A profile-scoped
localStorage mirror supplies the account, policy string and generation as hints;
missing or unreadable mirrors send an explicit nonmatching UUID. Windows update
the mirror from validated owner observations, without treating cross-window
storage events as authority. A matching account with a different
generation corrects stamps for new requests without retiring in-memory responses.
Copied data retains its original stamp, is rejected at the shared store when
stale, and recovers with a fresh read of its own query. A different account
triggers normal visible retirement; a denial or team change the owner recorded
does not. A missing or unreadable mirror alone is not an access change. A first
non-denied owner initializes the current stamp while preserving mounted observers,
rows, open menus and persisted snapshots. This also applies to the first launch
after upgrading a bound legacy owner with no
policy. TanStack keeps existing data and in-flight reads without refetching; urql
rereads only the queries whose original copied writes the shared owner rejects,
in the background while their current rows remain visible. Recovery dispatches
inside the exchange so cache rereads cannot replace the required network read;
its fresh persisted page then receives subsequent mutations and realtime updates.
Physical resets
issue new owner generations, so
delayed or missing mirror updates cannot admit pre-reset content.

CRM UI waits on each start for one `/crm/member-access` read, which is not
persisted: entry points stay visible meanwhile, and fields that link CRM
records appear once it answers. None of this changes storage admission or
server authorization.

An in-flight document or file load superseded by retirement retries its complete
load once, from its source identity with fresh credentials. This includes direct
binary reads outside active TanStack queries. It does not replay an old presigned
URL, reload an already-open editor, or retry indefinitely through further changes.

A proven denial or a change away from a known team clears nothing on the
device. CRM data already cached, including rows in lists painted from disk,
stays until it is read again, when the server refuses it, as for a revoked
document. Opening CRM or a record, returning to the window, and the no-access
view (as it opens and on Back) read access again once the last answer is half a
minute old, and its **Try again** reads at once: a denial then shows no access,
and a restore brings CRM back without a reload, in each open tab as the person
returns to it. The cache owner still runs the earlier full clear for an older
bundle that asks for it, and finishes a cleanup an earlier build began and an
interruption left before returning cached content.

A record read the server refuses with 401 or 403 reads access at once, sharing
a read under way, and fails only once that answer is in, so a record opened
just after a revoke stays loading and then shows no access rather than a failed
load. A read that allows the member again after a denial marks the CRM's
TanStack queries (keys under `crm`) stale and reads the ones on screen again, so
views that stayed open through the denial, such as the sidebar's pipelines,
fill again without a return to the window.

An advance in an allowed member's `visibility_revision` (incremented atomically
whenever a previously Team-visible CRM record loses team visibility, such as
moving a Team contact under a private company or making a Team record private,
for every member but the one who made the change, who keeps the record) clears
nothing: the owner records the revision and keeps its generation, so open views
stay as they are. As when a document is unshared, the records that went private
leave through their own Soup deletions, which the server sends to everyone who
lost them (below): rows leave open lists in place (open People lists read
again when a company goes, as on an archive), a record left open reads again
and shows that it is unavailable, and closed CRM reads of it are dropped, so
opening it reads the server before showing anything. The cache owner fences
each deleted record from sync runs as it deletes it, so a page read before the
deletion can't write it back. A
client that misses a deletion (offline, asleep or reconnecting when it went
out, or a failed delivery) drops the record on its next streamed cache sync,
as documents do through `documents-ids`: `crm-companies-ids` and
`crm-contacts-ids` list every company and person the viewer can still see, and
the cache deletes the ones it holds that they leave out. Clients still on the
paged backfill keep the record, as they keep an unshared document. Native binaries built before this rule still clear on the advance,
until they update. Initial allowed or team-less proofs, and legacy ready
snapshots upgrading into a revision, keep their data and generation. Lower revisions from stale proofs are rejected as stale
authority, and missing revisions during a temporary backend rollback preserve
the last recorded revision. Normalized
email-thread storage and native-mobile Soup persistence stay available through a
denial. The legacy TanStack `email-threads` scope remains disabled, as on
main; it is retained only to remove snapshots saved by earlier versions.

Company and contact rule labels do not fetch previews while access is denied;
the member's own thread labels remain available. Preview commands preserve their
server outcome across retirement but re-read instead of publishing stale counts.

Authored draft content, queued variables, UUIDs, leases and identity bindings
survive retirement. Successful mutations keep their real server outcome. Stale
queued responses settle identities without copied response content, projections
or link recipes, then revalidate. The draft journal receives the actual result
before that discard. A confirmed local settlement retry retains the original
request generation; a fresh HTTP attempt captures a new one. A mutation waits
only for its affected publications, so an unrelated read cannot hold its notice.

A queued write whose copied response can no longer be read does not stop a
denial: the clear retires that copy like every other, without reading the rest
of the entry, and keeps the write. Outside a denial, queue hydration still
rejects such an entry.

CRM routes initially show loading. A failed first read ends in the existing
retry state after one retry; **Try again** reads again. A failed later read
keeps the last answer. Only a denial closes CRM views and dialogs. A device
keeps CRM content it already cached after revocation until that content is read
again; this design introduces no offline TTL.

Team-view list edits still obtain a network-only settings baseline inside their
serialized mutation and retain the authoring account/session through the write.
A failed baseline read prevents PUT. Cross-client edits retain their existing
last-write-wins behavior.

Coordinator protocol 18 and the native permission commands must ship with this
web bundle. Older native binaries require an app update; there is no unguarded
cache fallback for the new bundle. New native binaries preserve the legacy cache
contract for older bundles that omit `generation`; new hosts always send an
explicit stamp for copied writes, including before initialization. Supplied
older or unknown generations are rejected under the shared owner lock. This reverse
compatibility supports native upgrades and web rollbacks, but does not add
retirement to an older bundle. Queue inspection sanitizes copied optimistic data
for every caller, so an older bundle with legacy queued `SaveEmailDraft` entries
may lose that optimistic display/recovery data after rollback. Authored command
variables remain; current bundles also use the preserved legacy recovery metadata.
Keep preference changes disabled until the client rollout is
complete, including already-open older builds. The server API cannot erase
content already downloaded by an older client.

Clients before the plain access query send `x-macro-crm-access-signal` on
storage requests; current clients don't. The storage service's and event stream
service's CORS keep allowing that request header while such clients remain
active, or their browser preflights fail. They get no CRM access hint in
responses and read `/crm/member-access` at sign-in, on focus, on reconnect and
after a refused CRM read.

Notifications follow the existing snapshot policy: a revoked member keeps
already-delivered CRM comment text and may still receive a previously queued
notification until delivery-time permission checks are added separately.
Opening its record always requires current access. Already copied text in
messages, documents, or agent transcripts is not retroactively redacted.

## Settings and record labels

Company and person headers show **Team** for their existing team visibility.
Archive remains a separate lifecycle control. This compatibility release keeps
its existing email-disable behavior. Restore resumes sharing unless an explicit
team block remains, and already honors future mail-preserving archive markers.
The web app has no separate company sync switch.

CRM settings and the opt-in dialog call the team exclusions **Blocked domains**
and the owner-only exclusions **My blocked domains**. The team list appears
once on each surface, with any member adding and only admins or owners removing.
Settings search targets these existing controls, not the retired team CRM switch.
A company header's **Email blocked** action opens CRM settings when its domains
match a team exclusion, including a parent domain, or its legacy sync bit is off.
Personal exclusions alone do not mark the company as blocked for the team.

The consolidation migration materializes non-archived sync-off company domains
as explicit `crm_blocked_domains` entries, preserving existing entries and dates.
It commits at most 500 domains per batch under the existing team privacy lock;
it never rewrites companies or clears `email_sync`. That compatibility bit also
vetoes contacts with personal addresses and companies without domains. The old
sync API stays available for rolling deployment: disabling an active company
also writes its domains to the list; enabling retains its existing exact-domain
removal behavior. Adding a domain to an active sync-off company also adds its
block. Union readers retain exclusions written by older instances after the
migration has passed a company; these implicit-only entries keep their old
company-linked lifetime until an updated writer materializes them. There is no
web per-company sync control.

Materialized entries have the same lifetime as any explicit team block: removing
a company domain or archiving and restoring the company does not remove them.
The active-company copy skips archives. This release does not set
`archive_preserves_email` on new archives: it keeps the old archive write. If a
later release has already marked an archive, repeat archive and restore preserve
its exact sync bit, including zero-domain contact vetoes. Trash also retains the
marker. This is the compatibility floor for the next release.

Archive provenance rolls out in two releases. This release adds nullable
`crm_blocked_domains.archive_company_id`, its partial index and FK, and teaches
all explicit writers to clear provenance and restore to delete only sourced
rows. Unmarked legacy archives retain their existing restore behavior. A follow-up
release may activate mail-preserving archives and populate old archive-derived
entries only after all services run this compatible code. It will set
`archive_preserves_email` on new archives, leaving their sync bit and domain list
untouched; admins can then read their eligible company threads while archived.
Never roll back below this compatibility release after activation: an older
binary ignores the marker and can lift a domainless contact veto on restore,
and cannot distinguish explicit from archive-derived blocks. New archives are
excluded from that backfill by `archive_preserves_email`.
Contact vetoes remain scoped to the contact's addresses; a personal-provider
address never becomes a team domain entry. Consent and access are unchanged.

## Consent and exclusions

- Each person explicitly opts their primary mailbox into sharing the full content
  of all available past and future emails. Consent names the exact email-link ID.
  Secondary/new connections do not inherit consent. Mailbox lifecycle changes revoke the grant even if the connection keeps the same ID; ordinary token refresh does not. Leaving a team deletes consent.
- Team domains exclude every contributor. Any member may add one; existing team
  admin/owner roles may remove one. There is no separate CRM-admin role in the
  current membership model.
- Personal domains exclude only the caller's contributions. Another consenting
  teammate's copy may remain visible. Personal lists are returned only to their owner.
- Thread exceptions exclude the mailbox owner's copy of one thread for this
  team, including messages already shared and future messages in that same thread.
  They also exclude the owner's copies of that conversation in their other
  mailboxes (matched by the global id of its first message that isn't a draft,
  the key the Team read deduplicates by); clearing one re-backfills all of them.
  A different member's eligible copy of the same conversation remains visible,
  including overlapping messages; this is not a team-wide redaction. Ordinary
  mailbox access and separately granted access remain independent.
- Sales Email currently reads the viewer's own mailbox, not teammates'
  contributed copies. Their own copy remains visible there, matching personal
  blocked-domain behavior; thread exceptions do not change that mailbox access.
- Owners add an exception from their thread's **Exclude thread from CRM**
  action beside sharing in its menu. It explains when ownership or mailbox
  consent prevents exclusion.
  A failed background check preserves the last known exclusion state while
  disabling the action until a successful read.
  **Email settings → Excluded threads** lists only their own exclusions, fifty
  per page. Each thread uses the existing email mention (icon, subject, hover
  preview, and split navigation). Inline titles come from the owner-scoped list;
  full previews load only when opened. **Remove** clears the exclusion without
  opening the thread, including after mailbox sharing is turned off. Removing
  an exception restores eligibility only if consent and every other exclusion
  still allow it.
  The same controls are available in the phone menu and settings drawer.
  `GET /crm/email-privacy/threads?thread_id=<uuid>` returns zero or one own
  exclusion for the thread menu, with no continuation; `after` and `thread_id` are
  mutually exclusive. Thread menu and settings readers share cache invalidation;
  successful thread changes cancel pending owner reads before refreshing them,
  so a response from before the write cannot restore a removed exclusion.
- Thread exceptions do not immediately recompute first/last interaction dates,
  matching personal blocked domains. Existing company/contact records, archive
  state, sources and prior interaction metadata remain. Normal population uses
  only eligible stored messages when it next updates interaction ranges.
- A domain also covers subdomains, with a dot boundary: `acme.com` covers
  `sales.acme.com`, but not `notacme.com`. Any blocked sender/recipient in any
  non-draft message excludes the whole thread, including mixed-company threads.
- Adding a domain that covers an affected connected primary mailbox is refused
  with HTTP 400 and the usual `{ message }` validation response. Team blocks
  protect every current member, independent of consent or CRM viewing access;
  personal blocks protect only the caller. The legacy company sync-off API applies
  the same guard because it creates domain exclusions. Unmarked archives still
  apply that guard; retries of marked archives preserve eligibility and skip it.
  The SDK surfaces the server explanation. A child of the mailbox domain is still permitted.
  Settings explain refusals at the input and report existing matches beside
  their entries, without removing them. Company-domain explanations note that
  own-domain colleagues are already skipped; personal-provider explanations
  only describe the whole-mailbox email effect.
- Adding an exclusion or withdrawing consent hides matching email contributions
  on subsequent CRM reads, including direct thread authorization. Existing company
  and contact records and prior interaction metadata remain. A normal mailbox or
  separately granted thread access is independent of CRM contribution.
- Removing an exclusion or opting in schedules a backfill. Both lists are shown
  before opt-in. The Team and Me tabs use the same CRM eligibility rules.

## Enforcement and boundaries

Selected contribution has versioned member/mailbox rules, actor history and
compatible eligibility readers; see the [phased design](design/crm-selective-email-contribution.md).
No public operation activates it yet. Existing consents keep `mode = all` and
their original `enabled` value. A selected grant uses `enabled = false` and a
separate `selected_enabled` bit. Compatible readers recognize either grant;
older binaries ignore selected grants. Database guards reject legacy opt-ins
on selected rows, make legacy withdrawals clear both bits, and increment the
policy version when effective consent changes. Mailbox lifecycle revocation
clears both bits without reviving them on reconnect.

All three eligibility implementations resolve the active revision's thread,
address, contact, domain and company selectors. One matching non-draft participant
shares the whole thread. Contact selectors use every current `crm_contact_emails`
address; company selectors use current company domains and their subdomains.
Resolution requires the source record to remain in the contributor's team and
visible to their current role, including a contact's parent company. Deletion or
hiding from that role removes its match; changes take effect on subsequent reads.
The contributor's CRM viewing preference does not revoke contribution. Team and
personal domain vetoes and private-thread exceptions still win, and another
contributor's mailbox-local copy is evaluated independently.

Selected mailboxes also scope records. Population creates or updates a company or
contact from a selected mailbox only when the participant's address is a selected
address, a current address of a selected contact, or at a selected domain or
current company domain (dot-boundary subdomains included). A hidden contact,
a contact of a hidden company, or a hidden company counts only when the
mailbox's role sees hidden records, as in thread eligibility. Other participants
of a shared thread, and every participant of a thread selected only by its ID,
become no records from that mailbox; their mail is still shared on the records
that exist. The check is one predicate in population admission
(`companies_repo/email_privacy/admission.sql`), which live, history and personal
population run before writing. The locked write-time recheck doesn't repeat it:
population holds the team's shared email lock from admission to commit, and
rule, contact-address, company-domain and hide changes take it exclusively. All-mail
mailboxes are unchanged, and a teammate sharing all mail can still create those
records.

`EmailPrivacyService` in the CRM domain validates domains and authorizes typed team
receipts. The Axum GET/PUT `/crm/email-privacy` adapters extract identity,
forward a command, and map the response. Thread controls use
`GET /crm/email-privacy?consent_only=true`: only the effective `enabled` bit and
current `mailbox_email`/`mailbox_link_id`, without any domain queries. Its
owner/session CRM cache key is separate from the full settings response; privacy
mutations update both and refresh thread-exclusion queries.
`set_thread_exclusion` takes `thread_id`
and `excluded`; identity always comes from the authenticated team receipt, and
both setting and clearing require ownership of that thread's mailbox. It is
idempotent and can be set before consent. `GET /crm/email-privacy/threads?after=…`
returns the owner's keyset-paginated exceptions and their current subjects.
The SQL repository persists consent, domain lists and thread exceptions; it
commits backfill requests in an outbox with the mutation.

CRM-scoped REST and GraphQL email previews read the primary database so a
committed withdrawal or exclusion cannot be undone by replica lag during refresh.
Ordinary inbox lists retain replica reads; primary failures never fall back to
stale CRM eligibility. A successful privacy write stays saved if a client refresh
fails: other readers and the owner's exception pages still refresh, and the UI
reports the refresh failure separately with a reload prompt.

`crm_email_thread_allowed` is shared by CRM-scoped email listing and direct thread
access. It verifies the mailbox, current membership, explicit consent, and
whole-thread participant exclusions. The separate
`crm_email_thread_excluded(team, user, link, thread)` predicate is a veto regardless
of domain eligibility; it also matches an exception on the owner's copy of the
same conversation in another of their mailboxes. For an owner with several
mailboxes it finds the conversation's copies by global id and checks each
copy's exceptions by thread.
`crm_email_thread_exclusions` holds team/member/mailbox/thread identities,
with deletion cascades for membership, mailbox and thread. Selected inclusion
retains this veto. Labels and folders are not implemented: future
target-specific exclusion tables can keep their own foreign keys and add
predicates alongside this one, without changing thread exceptions.
`crm_email_domain_blocked` also honors
legacy company `email_sync = false` exclusions. The ingestion interaction scan
(`crates/databases/crm/outbound/src/companies_repo/email_privacy/interactions.sql`) and the
Team view's read of one record's emails (`push_allowed` in
`crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope.rs`, with the
contributing inboxes in `dynamic/resolve.rs`) apply the same rules without calling
`crm_email_thread_allowed` per thread; change them together, and keep their parity
tests against the functions passing. In `interactions.sql`, consent and per-source
block flags (`crm_personal_email_blocklist`, `crm_blocked_domains`, and legacy
`email_sync = false` companies) are checked once so absent consent, a self-blocked
target domain, or an empty `selected` ruleset short-circuits before reading message
history. Contacts with at most 200 recipient rows resolve sent messages by primary
key; larger contacts intersect `idx_email_messages_link_id_sent_date` with
`idx_email_message_recipients_contact_id_message_id` index-only and resolve
`email_messages` rows lazily in timestamp order (`LIMIT 1`), while received messages
stream lazily from `idx_email_messages_from_contact_received_occurred` bounded by
the winning sent timestamp (both sent and received paths cap lazy probes at 32
rows before deduplicating by `thread_id`). Per-thread participant enumeration
runs only for the threads needed to find the earliest and latest eligible
endpoints (and is skipped altogether in `all` mode when the mailbox has no
active blocks). The same per-thread predicate applies the private-record veto
whenever the team holds a private record: it matches each thread's participants
against the team's private contacts and private-company domains, resolved once
per scan, rather than calling `crm_email_thread_private` per thread, and a
private target address short-circuits before reading message history.
The Team reader calls `crm_email_thread_excluded` for each candidate and each
competing copy before choosing the conversation's representative.
It also applies the reader's part of direct thread access to every thread
outside the reader's own inboxes (`hidden_veto` in
`crates/email/email/outbound/src/email_pg_repo/dynamic/query/`), in the optimized and
the general Team reads: a thread with no participant outside the reader's own
domain on a message that isn't a draft is left out for every role, as is one
where a participant outside that domain, in any message including drafts, is a
team contact of a company with email sync off; a hidden contact, or a contact
of a hidden company, leaves it out for plain members. Admins and owners still
list threads with hidden contacts. A Team list therefore leaves out the threads
that these rules keep the reader from opening, so a record at the team's own
domain lists only its conversations with someone outside it. Interaction dates
and counts on the record are unchanged.
Macro's own sign-in mail, a thread with a message from or to one of
`SIGN_IN_SENDERS` (`crates/types/models/email_types/src/sign_in_email.rs`), is
never shared through the CRM: its code signs the recipient in. Database
triggers on `email_messages` and `email_message_recipients` set the thread's
`email_threads.hidden_reason` to `macro_sign_in` as such a message or recipient
is written, by any writer (sync, backfills, sent mail and drafts), and the
migration that added them flagged the threads already holding sign-in mail.
`email_is_macro_sign_in_address` holds the database's copy of the sender list;
a test keeps it equal to `SIGN_IN_SENDERS`. `crm_email_thread_allowed` refuses a
flagged thread, so the general Team read, direct thread access (single, batch
and explain) and the interaction scan all leave it out, and every stream of the
optimized Team read skips it before matching its messages, for every reader,
the recipient included. Nothing clears the flag: deleting the sign-in message
leaves its thread out of team reads. The recipient still reads it in Mail, and
a share the recipient makes themselves still applies. `hidden_reason` is an
enum so that later system rules of the same kind can add their own reason.
The Team view's read takes the inboxes that contributed when its filters resolved
and rechecks each thread's consent and exclusions. Every Team reader uses
one read-only repeatable-read snapshot for mode resolution, discovery and page, like
the Owned reader, so an import cannot make a previously sparse set dense between statements.
An in-flight request answers from that snapshot; a withdrawal or new exclusion
committed during it takes effect on the next request. A new grant also shows mail
from the next request. General fallback reads retain that snapshot, including
when the initial resolution finds only all-mail contributors; opening a new
transaction could otherwise read a selected policy that skipped discovery.
Its address superset
relies on a message listing only its own inbox's contacts
(`parse_and_upsert_message_contacts`): a message naming another inbox's contact
can drop its thread from the Team view and let that thread hide the other copies
of its conversation. In both cases a lapse only hides email, never shows it. Writers and privacy changes use
shared/exclusive transaction advisory locks keyed by `crm-email:{team}`. Population
takes the shared privacy lock before the per-domain lock, parent-team `KEY SHARE`,
then mailbox `SHARE` and membership `KEY SHARE` before entity writes. Privacy changes take the exclusive lock first. Consent admission
retains the parent team, exact primary mailbox `FOR SHARE` and membership `FOR KEY SHARE` before writing consent; lifecycle
writers already own the mailbox row and revoke consent without taking a privacy
lock. This preserves mailbox-before-consent ordering and prevents an opt-in racing
a disconnect from reviving sharing.

Historical fan-out resolves the consented primary mailbox first. Each queued contact
job is admitted before metadata enrichment and rechecked inside its write transaction.
Interaction ranges are recomputed from eligible stored messages, rather than trusting
the old job's timestamps or direction. Only eligible sent history creates companies;
received-only history can update an existing company. Personal-provider contacts use the same consent and interaction checks, preserve the team’s personal-email filter, and are created without a company only from eligible sent history. Email bodies remain in the
email store; CRM grants access to eligible existing threads.

The email-service outbox worker publishes retryable historical jobs, then deletes
the outbox row in its transaction. Publication may duplicate after a crash; consumers
are idempotent and revalidate current consent and exclusions. After opt-out, pending
outbox requests are discarded by the publisher and already-published jobs no-op.
Withdrawing consent does not wait for an outbox row locked by a publisher's network
request. Other publishers skip locked requests and retry after a failed publication. Optional
W3C trace context is persisted with each request, adopted by the publisher, and
carried through queue delivery, retries, and contact fan-out without logging
mailbox identities or message payloads.

## Rollout

### Private record foundation

Companies and contacts have a `visibility` field defaulting to `team`, a nullable
`user_id` for private ownership, and nullable `created_by` provenance. Existing
records remain Team; migration does not infer creators. A private record must
name an owner. The team's unique domain reservation remains unchanged. A person's
explicit setting is separate from an inherited private company, so restoring a
company cannot publish an independently private person.

Single-record, batch and import access checks enforce private ownership before
archive role privileges. Admins and team owners have no private-record exception.
CRM membership and viewing access remain required even for the private owner.
REST record previews apply those same checks to merged survivors and omit every
field of inaccessible records, including the domain used for company logos.
Pipeline record names require private ownership and effective CRM access for
private records or private parents. Their existing exception for naming Team
records without CRM viewing access remains. CRM company and contact lists,
single-company contact pages, search and enrichment, associations, activity and
property-edge lookups, automatic call linking, pipeline `record_entries` probes,
admin company and contact merges, email-privacy and blocked-domain reads and
removals, live email-rule discovery, personal and team event/webhook audiences,
team activity feeds, attention candidate gating, newly added CRM entity-reference
properties and database and pipeline cells (an undo may put back what a cell
held), GraphQL `soupUpdates` hydration (which omits inaccessible CRM
`Updated` records without disclosing private IDs) all enforce private-record
and private-parent ownership.
The visibility domain service reads current membership, ownership and contribution
source facts from the primary. Creator attribution or sole contribution supplies
eligibility; another person's retained contribution or privately owned child vetoes
it, including mail contributed by a former team member. A legacy record with neither creator attribution nor contributed mail has no
eligible owner. Contributor provenance remains relevant after consent withdrawal
while the source rows remain on the record.

Manual company/person creation and imports record the authenticated member as creator;
shared-mail and unknown internal authors remain unattributed. Creation and domain
edits answer for another member's private company exactly as for an archived
company the caller can't see: the same error and wording, with no holder and no
mention of privacy, including to admins and team owners. The private owner
retains the ordinary duplicate-domain response. Replaying a company creation by ID
cannot retrieve another member's private record. Person creation also checks its
private parent before replaying an ID. Both team-level and company-scoped person
creation refuse another member's private company domain (even if the team blocks
mail from that domain) and refuse any email held as a primary or further address
by another member's private contact or private company's contact, never falling
back to a Team-visible person. An authorized private owner adding a person at
their own active private company's blocked domain keeps the private parent
without changing mail blocking; an archived private company is refused
explicitly. Unfiled-contact filing never puts a Team person under a private
company, and files a private person as their owner would: under a Team company
or the owner's own private company, never a teammate's. A private person whose
domain has no company stays unfiled, whether filed later or created as Just me,
since a new Team company would show teammates their domain. These refusals count as skipped, not retryable failures.
A company created
implicitly by a manual person receives that same creator attribution. Natural-key
lookups and CRM email-scope prechecks apply contact and parent ownership before
returning data, status flags, or ambiguous-match errors. Contact email and parent
reassignment edits enforce the same private-domain, private-address, and
destination-company ownership checks as manual creation, and CSV phone imports
append only to contacts visible to the importing member. Manual and CSV creations
coordinate private-record reservations on a dedicated `crm-private-records:{team}`
advisory lock (never waiting on `crm-email:{team}` holders such as Team Trash
restores, mailbox teardowns, merges, or policy edits when no private-record
mutation is in flight; a Just me create is such a mutation and waits for them)
and return a retryable contention error rather than a server error if a
private-record lock wait exceeds five seconds. Every writer
that introduces private records onto a team (Trash restores containing private
snapshots, making a Team record private, and creating a record as Just me)
must acquire exclusive `crm-email:{team}` before exclusive
`crm-private-records:{team}` so readers and contact updates that hold
`crm-email:{team}` across both the `team_has_private_records` probe and
transaction commit can rely on a `false` probe remaining valid until commit.
Unlocked preflight reads (such as `population_interactions` before population
takes `crm-email:{team}`) do not receive that cross-statement guarantee;
population revalidates under shared `crm-email:{team}` before committing
records. CSV imports
resolve only the requested domains in batched, ownership-filtered lookups rather
than preloading the whole team's domain map; contact imports match already-visible
contacts by email first, while new creations hitting invalid, private-domain,
private-address, or contended conflicts are refused per row without aborting
unrelated rows, caching name-validation refusals against the domain, or stacking
lock waits across repeated rows of one contended domain. Selective contribution
policy previews and rule-target validation enforce private-record ownership on
company and contact rule targets, omit threads vetoed by private participants
from current and proposed counts, and count a private-record veto as `denied`
only when the previewing mailbox owner owns the private record causing it.

Sharing-rules previews keep their counts accurate rather than inflating proposed
totals to disguise threads withheld by another member's private participant. A
thread that matches a draft sharing rule without entering the preview count can
therefore hint that another member keeps one of its participants private. That
narrow signal is accepted by design: natural-key lookups, prechecks, and error
responses remain uniform elsewhere, saving the rule and observing which threads
contribute to the team CRM exposes essentially the same aggregate behavior, and
neither the UI nor customer documentation displays any notice about private
participant omissions.

Private authoring is behind `enable-crm-private-records`, which has no
local/dev default. Only a member's own signed-in session makes a company or
person private or Team again; bots, internal callers and programs acting with a
member's access (an agent, a routine, an artifact's page, an account manager's
credential, a code-mode request), API keys and SDK tokens are refused, as is
everyone the flag is off for. The CRM routes decide who sent a request (anything
but `is_human_session`, `is_program_run`, or an internal caller) and run it as a
program's, so the visibility writes refuse it and a person it moves neither
turns private nor, moved out of a private company, Team again. The visibility read gives
`eligibility` only to a caller who may change it, since it rests on teammates'
private people and email. The change rereads its facts on the primary
under exclusive `crm-email:{team}`, then exclusive `crm-private-records:{team}`,
then the record's row. Team to Private needs an eligible record (above). A
refusal says only why (the person's company decides, teammates' email or
private people are part of the record, or nobody's ownership evidence) and never
names a contributor. Only the owner makes a private record Team again, and a
person under a private company follows the company. In one transaction, making
a record private advances the team's `visibility_revision` (and the actor's own
count, so only teammates see it move), marks the Trash
copies of a company's people with its new visibility, and records the
email-policy source change; making it Team again does the same without
advancing the revision. Moving a Team person under the mover's own private
company makes them private too, so it needs the same session, rollout and
eligibility; moving them out from under it, to a Team company or none, shares
them again, so it needs the same session and rollout. `GET` and `PUT` on `/crm/companies/{id}/visibility` and
`/crm/contacts/{id}/visibility` read and change it, and refusals carry a code
(`private_records_unavailable`, `inherited`, `shared_with_others`,
`no_ownership_evidence`). When the rollout flag can't be read (twice), the
read, the change and a move that changes who sees a person answer 503
`private_records_availability_unknown` instead of refusing: try again. Like an archive or restore, a change tells the people
who lose the record to drop it and those who gain it to read it; a request for
the visibility it already has tells no one. A company's Team people follow it,
so its viewers before the change stand for theirs: one viewer read, then a
deletion of the company and of every one of its Team people, however many (read
by id a page at a time), for each former viewer who can't see the company when
it is delivered. A person private on their own never reached those viewers and
isn't named to them. Moving a person under a private company tells their former
viewers the same way. The Team/Private
UI ships with the completed flow.

A member's private companies and people become Team when their membership ends.
A `BEFORE DELETE` trigger on `team_user` (`team_user_release_private_crm_records`)
converts them in the transaction that deletes the membership, so removal,
leaving and account deletion are all covered, and a compensated removal that
re-adds the member leaves them Team, as cascaded consent stays revoked. Deleting
an account ends its membership first (`user_release_private_crm_records`):
Postgres runs the `"User"` foreign-key actions in trigger-name order, so the owner
check could otherwise run before the `team_user` cascade. It skips a team being deleted, whose CRM cascades away. It locks
the member's records in id order, companies first, then invalidates the team's
sharing-rule previews and records one team source event
(`crm_email_policy_reconcile_team`, the statement the Rust bulk writers also
call), all before the delete cascades into the member's own previews: the order
CRM writers take them in after their own `team_user` row. It takes no advisory
lock. A member who keeps their membership but loses CRM access keeps their
private records; readers hide them until access returns. No visibility revision
is bumped, since records only gain visibility.

Mail eligibility withholds the whole thread when any sender or recipient belongs
to a private record, across every member's CRM copy. This includes draft
participants, further contact addresses, people inheriting their company's
privacy, and previously unseen addresses at a private company domain or its
subdomains. It applies to both contribution modes and every team role, including
the private owner. Ordinary mailbox access and stored mail remain unchanged.
Population uses the same veto before writing records or contribution sources; a
private company keeps its unique domain reservation. A snapshot-scoped, ordered
partial-index presence probe (`crm_email_team_has_private_records`) skips the
veto for teams with no private records; it never trusts the client flag. Keep
the pure-read private-mail SQL helpers `PARALLEL SAFE` so PostgreSQL preserves
parallel scans on the no-private path, hold population's privacy lock through
its gated scan and commit, and keep scoped alias probes using runtime addresses,
equal range bounds, and explicit ordering so plans stay index-backed under stale
statistics. High-volume histories with private co-participants still need
bounded eligibility work before private authoring can be enabled; the population
statement timeout remains 15 seconds. If a single-thread CRM access check hits
its 15-second statement timeout, only the CRM grant is denied; share-link,
direct, and project grants resolved in parallel still stand. Mailbox cleanup retains
private records and the people of private companies. A deletion takes only what
the deleter can read: a named person under a teammate's private company is
refused like a gone one, and deleting a company leaves each person there
private to someone else, unfiled and still theirs, out of the preview, counts
and Trash (or refuses, like a gone record, when an unfiled person already holds
that person's address, two of them share one, or there are more of them than a
deletion takes). Each Trash copy stores the member it is private to
(`crm_removed_records.user_id`, kept in step with a company's visibility like
`parent_visibility`); the Trash list, detail and a restore's answer omit
another current member's private copies and their counts, with no admin
exception, except to whoever made the removal, who saw every copy then; a
copy becomes another member's only when a company turns private after the
removal. **Restore all** brings them back private to their owner. Trash restore preserves
stored visibility and ownership; older snapshots default to Team. A restored
private person whose company is now private to another member comes back
unfiled, as that company's deletion would leave them. Deleted creator
attribution restores as unknown. A private copy whose owner is no longer a member,
because they left or deleted their account, comes back Team, as their live records
did when they left. The restore share-locks the owners' `team_user` rows before
inserting, so a concurrent leave waits for the restore and then converts what it
restored, or the restore waits for the leave. Before it locks any company or
person, a merge key-share-locks the `team_user` rows of the teammates whose rules
name the merged records or the people filed under them, then locks those rules'
consents, shared inboxes' included. A leave deletes that row, locks the shared
inboxes the member delegates, then makes their private records Team; one of those
can be a person filed under a company the merge locks, so the leave waits for the
merge instead of deadlocking with it. A person's snapshot also keeps
their company's visibility: a person removed from a private company that is no
longer in CRM, by its id or a merge, stays in the Trash instead of returning as
a Team-visible person without a company.

Alias storage is prepared separately: `crm_contact_emails.team_id` is derived
from its contact on every insert/update, backfilled in committed 1,000-row pages,
and checked for completeness before its scoped address index is built. This
schema deployment changes no service reads. Private-mail readers require that
backfill and its index to have deployed and been verified before their service
release. They resolve aliases through `(team_id, email, contact_id)` rather than
scanning the same address across other teams.

### Multi-inbox and shared-inbox support

Per-mailbox and promoted shared-inbox consent storage is keyed by
`(team_id, link_id)` (`(team_id, mailbox_link_id)` on `crm_email_backfill_outbox`),
with `owner_kind` (`member` | `shared`) and stored generated columns
`member_user_id` and `shared_macro_id` enforcing discriminated `ON DELETE CASCADE`
foreign keys to `team(id)`, `team_user(user_id, team_id)`, and
`promoted_shared_mailboxes(macro_id)`. `crm_email_policy_audit` records the
acting admin in `actor_user_id`, and `crm_email_policy_source_events` pages
team-level events in `(user_id, link_id)` key order via `crm_email_consent_team_user_link_idx`
(keeping `after_user_id` cursor-compatible with Step 2a workers during the
flag-off rolling deploy). Rollback floor: once `enable-crm-multi-inbox` has
allowed secondary consent rows to be created, rolling back requires a
mailbox-aware binary (disabling the flag blocks new multi-inbox writes without
deleting existing secondary rows, which Step 2a's scalar `(team_id, user_id)`
observer subquery cannot read).

Enrollment and policy authoring for secondary mailboxes and promoted shared
inboxes sit behind the default-off `enable-crm-multi-inbox` feature flag. The
flag gates enrollment, not reads: turning it off leaves every enrolled
secondary and shared inbox readable by the whole team, and a single admin with
the flag on can enroll a shared inbox that every teammate then reads. To stop
that exposure, stop sharing each mailbox: the owner's **Stop sharing** for a
secondary mailbox, or any admin's **Stop sharing** for a shared inbox. Both
work with the flag off.

- **Primary mailboxes:** Unchanged regardless of `enable-crm-multi-inbox`. With
  the flag off, `SetConsent(true)` and `initialize_policy_identity` enforce
  single-primary slot parity per `(team_id, user_id)`.
- **Secondary member mailboxes:** Opting in (`set_consent` or policy authoring)
  and previewing require `enable-crm-multi-inbox`. Opting in initializes
  `consent_incarnation` so history always runs via per-link policy work rather
  than the legacy per-user primary backfill payload. Inspecting and stopping or
  withdrawing an existing grant remain available even if the flag is turned off.
  If a secondary mailbox is later promoted to a shared inbox, its existing
  `'member'` consent is revoked immediately, the member retains self-service
  removal authority over records contributed under their `'member'` slot until
  an admin re-enrolls the link as `'shared'`, and `BEFORE DELETE ON team_user`
  enqueues token-fenced teardown before membership cascade deletes the consent row.
- **Promoted shared inboxes:** Enrolling and editing selective rules require a
  team admin or owner who is also connected to the mailbox via
  `macro_user_links` while `enable-crm-multi-inbox` is enabled. Any team admin
  or owner (whether connected or not, and even with the flag off) can inspect
  and stop an enrolled shared inbox. Unconnected non-admin members see no
  enrolled shared inboxes in settings or scoped consent checks. Selected-rule
  target visibility on a shared inbox requires at least one live `owner` or
  `admin` team delegate before hidden/archived targets are evaluated.
- **Hidden rule targets:** A hidden company or person that a selected rule
  names admits its mail only to readers who are team admins or owners, and only
  from a mailbox that may name hidden records itself: an admin's or owner's
  mailbox, or a shared inbox with a live admin delegate. Plain members never
  read mail that only a hidden target admits. `crm_email_thread_allowed(team,
  thread, reader_role)` takes the reader's role (thread access passes the
  requester's, Team reads the reader's); the two-argument form answers as an
  admin for the interactions scan and previews, which have no reader.
- **Own-address and own-domain isolation:** Population admission, write-time
  authority checks, and CRM thread-access grants require at least one thread
  participant external to both the requester's non-personal domain and the
  contributing mailbox's own non-personal domain(s); thread-access grants and
  Team reads count only messages that aren't drafts. Primary mailbox domains
  remain excluded even while a primary link needs reauthentication. Team domain
  blocking refuses domains of member primaries, actively-sharing secondaries,
  and actively-sharing promoted shared inboxes while they share.
- **Reads, thread access, and orphan teardown:** `crm_email_thread_allowed`,
  team-scoped email queries (`resolve.rs`, `query.rs`, `team_scope.rs`), and
  `entity_access` (`thread_access`, `threads_crm_granted`, `explain_thread_crm`)
  admit member primaries/secondaries with active `'member'` consent and promoted
  shared inboxes with active `'shared'` consent and at least one live
  `macro_user_links` delegate in the team. Company rules are unchanged by
  multi-inbox: a sync-off company's domains (archiving turns sync off) are
  blocked for every reader through the domain rules, and a hidden company
  vetoes plain members only through its contacts, so an address with no
  contact at its domain vetoes nobody.
  When the last team delegate leaves the team, the `AFTER DELETE ON team_user`
  trigger serializes on `email_links FOR NO KEY UPDATE`, atomically revokes the
  orphaned team's `'shared'` consent, records a system `withdrawn` audit event
  on active-to-disabled transition, and upserts a monotonic per-revocation token
  into `crm_email_teardown_queue(team_id, link_id, token)`. `crm_user_delete`
  drains queued `(link_id, token)` entries via `depopulate_orphaned_link_in_team`,
  which verifies the token and inactive consent under `email_links FOR NO KEY UPDATE`
  (so re-enrollment before teardown makes stale tokens a no-op and newer
  revocations are never cleared by older runs). Note on enqueue failure:
  `team_service` logs a failed `crm_user_delete` enqueue without automatic
  re-dispatch; consent revocation still commits atomically with `DELETE FROM team_user`,
  while queued record teardown remains in `crm_email_teardown_queue` until
  another `crm_user_delete` job runs for that team or a team admin removes the
  mailbox's records manually. Detaching a delegate connection while staying on
  the team revokes orphaned `'shared'` consent without enqueuing record teardown,
  leaving previously added records removable by team admins under Shared mailboxes.

#### Canonical mailbox lock order

Every path across detach (`PgMailboxSync::remove`), team departure triggers,
re-enrollment, population, `SetConsent`, `stop_sharing`, `mailbox_removal::remove`,
and orphan teardown acquires locks in one global order:

`[lock_email_privacy(team)]` -> `team_user` -> `email_links` (ordered by `id`) ->
`crm_email_consent` / `crm_email_teardown_queue` ->
(`crm_email_backfill_outbox` -> `crm_email_policy_work` ->
`crm_email_policy_previews` -> `crm_email_policy_audit`).

Team departure keeps that order around the private-records release
(`team_user_release_private_crm_records`, which locks the member's private
records and then the team's previews). `team_user_05_enqueue_promoted_member_crm_teardown`
sorts ahead of it among the `BEFORE DELETE` triggers and, in one pass ordered by
`id`, locks the member's own links `FOR KEY SHARE` and the shared inboxes they
delegate `FOR NO KEY UPDATE`, then those inboxes' `'shared'` consent rows. The
`AFTER DELETE` revocation then finds them already held. A company merge, under
the exclusive privacy lock, takes the `team_user` rows of the rules' owners and
then those rules' consents (`'shared'` included) before any company or person,
so it never holds a record a departure's release is waiting for.

Fenced record teardown (`depopulate_orphaned_link_in_team` and
`depopulate_departed_member_link_in_team`) acquires `email_links(link) FOR NO KEY UPDATE`
and verifies queued token / departure state + inactive consent in a fresh snapshot
without holding a row lock on `crm_email_consent` across `crm_companies FOR UPDATE`
(while unconditional link-deletion `depopulate_link_in_team` leaves `email_links`
unlocked so mid-teardown policy activation does not block), preventing lock cycles
with `record_merge` (`team_user FOR KEY SHARE` -> `crm_email_consent FOR UPDATE` ->
`crm_companies FOR UPDATE`).

The initial rollout is internal only. It depends on the full cache retirement and
generation contract, including a store build for native clients. Older installed
mobile builds can retain downloaded rows until their next full clear; do not
widen the rollout beyond internal users before compatible store builds ship.

### Email contribution rollout

The policy repository stores a server-generated `consent_incarnation` for each
consent lifetime. Inspection is side-effect free with the rollout flag on or off:
no consent row, identity initialization or historical work is created. Flag-on
legacy inspection returns a fingerprint token; flag-off legacy inspection is
read-only without an editable token. The first mutating request compares the
observed legacy state under mailbox/membership and privacy locks, initializes
identity without changing its grant, and transfers unfinished legacy history
atomically. This includes already-published work. Workers never initialize
identity. Membership leave cascades consent, and rejoining creates a fresh
incarnation before a new grant.

Modern tokens bind incarnation/version plus explicit mailbox and member authority;
legacy tokens also distinguish the existing consent row. Mailbox owner, primary,
deletion/disconnect/reauth state, grant identity/generation, team role and CRM
access changes cause a conflict. Sync activity, provider/history cursors,
`updated_at`, billing plan and seat fields do not. At submit the service rechecks
current eligibility under locks. A transient reauth that clears on the same
mailbox/grant is accepted when consent did not change; an actual revocation
changes version and cannot be undone by a delayed request. These checks add no
mailbox/member columns or triggers. Live target changes intentionally retain the
policy token and invalidate previews separately.

The own-member routes under `/crm/email-privacy/policy` provide GET/PUT,
`POST /validate`, `GET /history`, `GET /revisions/{revision}`, GET/POST `/preview`,
`DELETE /preview/{preview_id}` and `GET /correspondents`. Signed member-authorized agents activate
directly, with trusted provenance in the private audit trail. No administrator
can act for another member; scoped credentials retain their sharing refusal.
Inspection, history, saved definitions and withdrawal remain available when the
flag is off. CRM viewing denial does not remove private sharing controls.
The SDK exposes these routes under `macro.crm.emailPrivacy`, alongside existing
consent/domain/thread controls. Rule selectors take entity handles; inspection
creates handles without fetching CRM targets or mail content. `get()` reads
policy state, `settings()` reads domain exclusions, and `excludedThreads()`
iterates private exceptions. Separate reads avoid loading every exclusion for
an agent that only needs the policy token. Existing `crm.blockDomain` and
`unblockDomain` remain team-wide; their nested email-privacy counterparts are
personal. `setConsent(false)` retains legacy withdrawal while the gate is off.

SDK replacements, mode changes and modern withdrawal require the exact observed
token and a caller-supplied idempotency key. No conflict triggers an automatic
inspection or retry. Preview handles retain one slot identity; after replacement
they cannot read or cancel the newer preview. History is lazy and keyset-paged;
saved-definition handles load only on request. Code-mode documentation explains
whole-thread/live effects, overriding exclusions, retained CRM records and
partial counts. The member settings editor remains a separate UI proposal;
these wrappers change no server gate or rollout configuration.

`GET /correspondents` (SDK `correspondents()`) lists the companies and people a
mailbox recently wrote to and heard from, for choosing what to share. It is
authorized like `validate`, works before consent exists, changes nothing and
reads only the caller's mailbox: the newest 2,000 sent messages and 2,000
non-spam threads of the last 90 days, at most 50 recipients per message and 25
messages per thread, and a reply check on the newest 1,000 recipients. Drafts,
withheld threads and threads `crm_email_thread_excluded` keeps out (including
another copy of the conversation in the owner's other mailboxes) are left out;
so are the owner's own mailbox addresses, the read mailbox's domain, the team's
mailbox domains, personal providers, domains a Domain rule could not name, and
the domains (and their subdomains) `crm_email_domain_blocked` would refuse. Domains group as two-way
(at least one person there both wrote to the member and was written to),
inbound-only (people there wrote, with no such exchange), outbound-only or
automated (generic vendor domains, automated addresses only, or bulk-mail
headers on the latest inbound message of the 50 newest inbound-only domains, by
Mail's focus rule). It returns the 50 top
domains by group and recency with 20 people each. All reads share a five-second
deadline; running out answers 503 with no partial list.

Audit and policy-command outcomes carry incarnation/version. Preview and
historical work each occupy one replaceable member slot. Preview starts compare
`if_policy` and the observed `if_preview_id`; an identical request reuses its
stored progress or terminal outcome. A replacement must name the current slot
and receives a new server-generated preview ID. Keeping the slot after completion
or cancellation prevents delayed starts from resurrecting older work, without
initializing consent for a legacy preview.

Historical checkpoints and completion compare generation and work identity.
Small policy-command and source-event retry receipts remain until mailbox or
membership cleanup. A separate durable work row survives outbox publication;
null generation fields in the existing outbox denote legacy work. The first
explicit modern mutation restarts eligible history under its new generation.
Untouched all-mail members keep the legacy worker path. Mailbox or membership
deletion cascades private envelopes; deleting only consent cannot make old retry
results valid.

Contact address/parent edits, hides, company-hide cascades and sync deletion
record source events in the same transaction, only for referenced targets.
Imports of new IDs and metadata-only enrichment keep their existing write paths;
there are no per-row source triggers. Direct SQL and future matching writers
must use the same event hook. The source-event hook preserves its caller's
statement timeout. Company archive/restore and legacy sync transactions use a
15-second statement limit. Worker-owned metadata transactions retain their
15-second statement and 5-second lock limits.
The worker pages at most 100 raw saved-rule references before checking whether a
revision is active, so inactive history cannot turn a miss into an
unbounded scan. Reverse indexes live only on `crm_email_rule_contacts` and
`crm_email_rule_companies`; ordinary mail ingestion maintains neither. Source
IDs have no record FK so deletion can still be reconciled. Team deletion removes
its pending source events. Active selected policies receive coalesced history
and content-free system audit entries; stable event receipts prevent duplicate
history after a retry. Matching edits also invalidate preview metadata in the
same transaction. Bulk teardown keeps its original plain deletes with no rules;
a fresh team-level reverse-index probe after deletion detects first activation
that committed while teardown waited. It emits one coarse team reconciliation
event, paged over raw consent owners. Referenced deletion returns IDs and resolves
references in a new statement. No team privacy lock is held through bulk teardown.

The separate preview poller scans a read-only repeatable-read mailbox snapshot,
100 raw threads per page, at most 10,000 threads and five minutes from enqueue.
Statements have at most 15 seconds, reduced to remaining time. Results are counts
only; partial results are lower bounds. A retained member slot, a thirty-second
new-request interval, conditional completion and cancellation bound retries and
late writes. Previewing never initializes consent or schedules contribution.
Ordinary mail imports preserve its as-of result; matching/privacy changes mark it
stale. The only new due index is on preview metadata, not email tables.

Deploy compatible source-event and preview workers before enabling authoring.
The initial default-off rollout has no saved rule references and emits no coarse
`team` events. After activation, teardown can emit those events even with the
flag off; pre-3c workers cannot deserialize them. Stop the new event producers
and drain their events with compatible workers before rolling workers back.
Disabling the flag alone is not a compatible worker rollback.

Modern history pages at most 100 raw mailbox contacts through the existing
mailbox/address index, with sent-capable contacts before the received pass.
Each contact reauthorizes before enrichment and in the population transaction;
page completion compares incarnation, version, work ID and cursor. Same-lifetime
version changes durably restart unfinished history; a different incarnation
cannot adopt an old job. The outbox retains a 15-minute recovery signal until
progress republishes it or exact-generation completion removes it. Legacy
publication still deletes its outbox row and uses the existing contact fan-out;
legacy history cannot consume initialized consent. New live-mail hints carry an
explicit marker and reconcile against current stored eligibility. The first sharing mutation
replaces unfinished legacy history atomically when initializing identity;
old unmarked live notifications must be drained before activation.

Selected contribution remains default-off under
`enable-crm-selective-email-contribution`; the policy API refuses grants if the
flag is false, missing or unavailable. The earlier eligibility migration refused to run
if any consent is already in selected mode. It replaces the SQL function before
new binaries roll out, while older Team and ingestion queries still require the
legacy bit. That window is safe because every existing consent is all-mail and
the policy API had not yet shipped. The flag must remain off until all
three readers, generation-safe historical work and the PR 5
performance gates pass, including the 1m-thread mailbox tier and a work bound for
unmatched live target expansions and mailbox-contact discovery. The positive-
thread probe's result cap alone does not bound that discovery work. CRM-scoped
email search is deferred and rejects CRM filters with HTTP 400 without reading
team mail; fourth-reader eligibility parity is required before activation only
if that search ships first. Audit all live-source event producers, including
member role changes, before activation. The API phase must also close the
first-activation/bulk-deletion race: target locks and a fresh reference check
must cover references committed while teardown waits, without holding the team
privacy lock across long cascades. The remote flag controls future writes,
never enforcement of stored restrictions.

The optimized and General Team readers resolve contribution modes inside their
read snapshot.
When none of the requested contributors uses selected mode, the optimized reader
emits the existing all-mail probe and page SQL without selected-rule CTEs or
predicates. General keeps its scalar page SQL and skips selected discovery in
that case. Mode changes committed during a request apply to the next request,
just like withdrawals and
private-thread exceptions. Deterministic transition tests cover both directions.

The Team reader keeps a shared ten-second deadline for its probes and pages.
For selected mailboxes, an injected CRM discovery core resolves each distinct
live contact/company source once and preserves each contributor's visibility.
The positive-target probe and page reuse its complete contact IDs in the same
snapshot. A small-input path is selected before expansion (up to eight selected
contributors and 4,000 raw references); larger scopes fold shared sources and
keyset-page mailbox contacts. Exact-address policies use existing indexed
lookups until their estimated cross product exceeds 50,000, then scan within the
same work budget. No hot email-table index is added.

Discovery caps contributors (1,000), raw references/live contact addresses/live
company domains (50,000 each), one live value (4 KiB), source text (8 MiB), raw
mailbox contacts (250,000), contact text (32 MiB), suffix checks (750,000),
membership checks (250,000), and its shared deadline (ten seconds). Counts apply
before filtering/deduplication. Suffix checks apply only to mailboxes with their
own applicable domain selectors, including live company domains. A complete
result or an explicit error is required; truncating discovery cannot authorize
a partial feed. The small SQL aggregate may materialize the bounded raw page
before the text-byte check.

Both policy validation and replacement use this same checker against the
proposed owner policy and the other active selected contributors. Validation is
read-only; replacement repeats admission inside its locked transaction before
granting. Successful admission restores the mutation's existing 15-second
statement timeout for subsequent writes. Failure returns HTTP 400 with the limit
name/maximum and leaves consent, identity, historical work, audit and idempotency
unchanged. Subsequent live-source growth may exceed a bound: Team reads then
return HTTP 503 with that limit,
record the limit and work counters on `crm.email_rules.discovery`, and return no
partial result or advanced cursor. Public errors omit observed team usage and
private target values. Withdrawal and all-mail behavior remain independent.

More than eight distinct live sources start with bounded first-page batches:
at most 128 sources and eight values per source. Full sources continue by keyset;
all prefetched raw rows are charged before continuations. Small source sets keep
the single-source queries, and neither path truncates the discovered set.

General fallback keeps mode resolution, discovery and its page in one snapshot.
Discovery bounds do not bound every later candidate/message/fallback cost;
those remain activation checks.

Address-filtered Team All Mail pages also use the optimized reader for
ViewedUpdated sorting when their filter does not inspect view history. A saved
view time overrides message recency. Sparse matches look up history by primary
key; dense pages merge viewed and never-viewed sources and refill in the same
snapshot. The same eligibility and competing-copy checks apply in every round.
Any later failure returns an error, never a partial page. Window sizes bound
emitted candidates, not all rejected source rows or timestamp ties; the existing
request deadline still applies. Other unsupported sorts and filters retain
General. The common `crm.team_email_read` span records sort and chosen path.

The optimized reader probes positive targets first, so sparse selections do not
require walking a record's entire mailbox history. In a selected page, each
candidate and competing-copy check expands its non-draft participants once and
reuses the complete set for inclusion and domain vetoes. An early matching
participant never hides a private participant later in the thread. This removes
duplicate message/recipient work; it does not cap the length of a thread or the
number of candidates. Per-thread eligibility keeps
only the bounded live target IDs and probes their indexed addresses or domains,
so it does not repeat that expansion for each thread. Selected-policy target
resolution fences mailbox contact and participant lookups. Company domains are
fenced by company ID before checking team membership, so stale estimates cannot
substitute a whole-team domain scan. Candidate contacts stream with `UNION ALL`;
duplicates only make the probe conservatively choose another stream, while the
page deduplicates thread IDs. Record probes and sparse pages reuse the shared
indexed sender/recipient branches, without adding
index maintenance to ordinary contact ingestion.
All-mail-only reads retain their existing candidate path. Ingestion has a
fifteen-second statement bound, including admission before enrichment, and
rechecks eligibility in the population transaction. These bounds do not change
which mail is eligible.

Population scans address history before locking the mailbox row. A non-locking
admission probe rejects stale work first; after the scan, a fresh `READ COMMITTED`
check locks the current primary mailbox and membership, then rechecks consent and
the queued generation before any CRM write. Disconnect, deletion, reauthentication,
loss of primary status or membership, and withdrawn/replaced consent invalidate
the scanned result. The row guards remain through commit. Shared team privacy and
per-address teardown locks still cover the scan and writes, preserving exclusion
and depopulation serialization without holding up mailbox sync for the history
scan. `crm.email_interaction_scan` and `crm.email_authority_recheck` distinguish the
two phases under `crm.email_eligibility`.

The scan also returns the two messages and matched contacts that supply its
dates and direction. After taking the authority guards, population validates
those facts with primary-key probes: mailbox/thread, dates, direction, draft and
provider-missing state, and sender/recipient address. Changed or deleted evidence
returns `Contended`, which the population worker retries later; the retry
rescans without a mailbox lock. `crm.email_history_witnesses` measures this bounded
check. It does not rescan a thread or freeze all mailbox history: messages added
or changed outside these witnesses retain the existing asynchronous population
and cleanup behavior.

A failed population (`Contended` included) is hidden on the CRM population
queue for 30 seconds doubling to 15 minutes, with jitter. A contact with a
pending entry is given up after six failed attempts; without one it uses a
30-delivery limit. One refused its team's four population slots never waits
for one: it is hidden for 5 seconds doubling to an hour, with jitter
(`email_core::crm_population`). A policy history page (up to 100 contacts) is
retried whole, up to 30 deliveries: its cursor has not moved, so the retry scans every contact of the
page again, and its writes are idempotent. Lock-wait contention already takes
this path. Changed evidence adds
to it only when one of a contact's two witness messages changes between that
contact's scan and its guards, so a page is not expected to repeat for the same
contact.

The six-attempt limit counts failed populations recorded on a pending entry.
Uncoalesced requests and missing or failed pending counts use the 30-delivery
fallback: every delivery counts, including failed lookups, pending reads and
slot refusals. The limit is checked when population fails, so 29 refusals can
make its first failure terminal. Lookups and pending reads use the failure
backoff; slot errors use the team-busy backoff. Failed
pending-entry cleanup leaves the message for redelivery. Those paths can reach
the queue's 100-receive redrive limit. If a live request loses its merged hints,
the consumer first recovers dates and direction from eligible stored mail, even
when another claim has rebuilt the lost entry, then
rechecks eligibility at the write. This never substitutes live consent for a
historical job's original authority.

Thread-exclusion controls and API writes are gated by the remote
`enable-crm-thread-exclusions` flag, on for everyone in PostHog since
2026-12-03 and off without a PostHog answer. The
web registry has no dev default or local override; the CRM domain independently
requires a successful enabled snapshot for the authenticated caller before
setting or clearing an exception. Missing flags, failed evaluations and service
constructions without the gate all refuse these writes. Other privacy settings
and existing exclusion enforcement remain active when the flag is off.

DSS and email-service binaries can briefly run different versions. An older
population binary ignores an existing exception row and may populate from the
excluded thread until that worker restarts with the new query. Older Team email
readers with an inlined eligibility rule also ignore thread exceptions; readers
that call the replaced SQL function and direct-access checks enforce its veto.
Keep the flag off until every ingestion and Team email reader binary is confirmed
to run the new code; creating or enabling the remote flag is a separate rollout
action. Rolling back an application binary preserves the SQL veto while the
migration remains applied, but restores these limitations in inlined readers and
population.

The first privacy migration starts with no individual consents. In one transaction,
it takes a write barrier on `team_crm_settings`, turns off the retired
`crm_enabled` switch, and installs a statement trigger that rejects any UPDATE
naming that column. This also rejects the UPDATE arm of a legacy enable/disable
upsert, including when its settings row is missing. The old disable transaction
therefore fails before its company/contact deletes. Plain settings creation still
coerces the switch to false; current governance updates and ordinary record/team
deletion remain available.

The barrier waits for previously admitted legacy write transactions to finish.
A five-second lock timeout rolls the entire migration back; the automatic
migration-first deployment then stops before deploying services. An old purge
that commits before the barrier is acquired is still pre-cutover behavior. After
successful cutover, old enable/disable endpoints return errors instead of purging
records or enrolling mailboxes. No manual endpoint-routing change is required for
this protection. Older readers and population workers fail closed on the false
switch, so CRM availability can be temporarily reduced during rolling deployment.
The existing CRM product rollout feature flag is unchanged.

Older consumers can acknowledge backfill work without populating records while
the retired flag is false. The initial automatic release therefore deployed
email-service and verified its pub/sub consumers before document-storage-service.
That one-time ordering was removed once every environment ran the new consumers;
both services now deploy in the shared parallel matrix like every other service.
Publication remains at least once and consumers revalidate eligibility.

Current team responses report CRM available. The old team-enable endpoint no-ops
without enrolling mailboxes; team-disable requests are rejected, preventing its
former purge behavior. Rollback removes the new privacy state and leaves the old
team switch off, requiring an explicit decision before old sharing is re-enabled.

## Historical verification

The following checks describe the October 14, 2026 implementation and its then-current
base. They do not establish validation of the later main integration or mailbox
lifecycle changes. Current-source checks are recorded with the PR review evidence.

- 639 Rust unit/integration tests passed: CRM library 247 plus 19 integration
  tests, teams 266, direct thread authorization 48, CRM email queries 28,
  Soup model and CRM association tests 23, and email backfill outbox 8. The live Apollo test
  remains ignored. Tests use a separately migrated local database and
  `RUST_TEST_THREADS=4`.
- Privacy coverage includes empty consent on rollout, rollback, withdrawal,
  mixed-thread BCC exclusions, subdomains, personal versus team scope, secondary
  mailboxes, membership removal, and stale ingestion jobs. Outbox coverage uses
  PostgreSQL and a local SQS test server for successful publication, retry,
  disconnected mailboxes, concurrent publishers, and withdrawal during publication.
- Frontend CRM and contact tooltip suites: 112 passed, including cache invalidation,
  failed withdrawal, disconnected mailboxes, and responses arriving after an
  identity change. Whole-app TypeScript checking and `just check` passed.
- Historical workspace SQLx preparation passed. Current preparation excludes test-query metadata, per the database development guide. Static
  queries use checked macros; dynamic email filters bind values. Ingestion uses
  existing mailbox/address, recipient, sender, and thread indexes, and aggregates
  by thread before evaluating whole-thread privacy.
- Desktop member/admin and mobile browser checks exercised the real privacy UI
  and query adapter against a local fixture: list edits, removal permissions,
  opt-in, withdrawal, dialog scrolling, banner state, and disconnected mailboxes.
  These browser checks do not exercise a deployed version of the new API.

### Manual contact edits and assigned personal addresses

Adding a missing email or linking/switching a personal-provider contact remains
available without mailbox consent. These edits never enable company email sync
or enroll a mailbox. The contact ID, name, archive state and manual company are
preserved during subsequent sync and source cleanup.

When the assigned company has email sync disabled, personal-email processing
skips interaction and source updates. An enabled company permits refresh only
from eligible stored history under valid exact-primary consent and applicable
team/personal exclusions. Contact email lists and direct CRM thread access keep
the same parent restriction. Reassignment coordinates with population and
privacy changes before acquiring domain/parent locks.
