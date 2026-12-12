# Passwords

Passwords is a Macro-managed **team vault**. Macro servers decrypt values to
serve authorized humans. This is not a zero-knowledge personal password manager:
the service, its operators, and its infrastructure are inside the trust boundary.
The `enable-passwords-v1` PostHog flag controls discovery and backend admission; authorization remains
mandatory regardless of the flag.

## Model and boundaries

`crates/passwords/passwords` owns items, typed fields, versions, folders, user/team grants,
favorites, last use, and activity. Its domain service owns human membership, grant and administrator policy. Inbound Axum handlers translate authenticated
requests; PostgreSQL and OpenBao implement repository and secret-provider ports.
The provider boundary allows future 1Password and Bitwarden implementations.

Favorites are private per-user preferences, available to anyone with current
human view access. PUT/DELETE `/passwords/teams/{team}/items/{item}/favorite`
changes only that preference: no credential lease, revision/version change or
shared Activity entry. List, detail and import matching project the viewer's
flag with a bounded bulk lookup. Create/import seeds the creator's initial flag
atomically with item insertion; retries and subsequent saves never reseed it.
Membership and physical item deletion cascade; soft deletion clears preferences.
Existing true metadata flags are copied to creators who remain members, in
independently committed keyset pages. The legacy JSON flag remains for rollback;
removing it is a follow-up after older writers are retired.

Document storage hosts the routes because it already owns the authenticated
content API, database pool, and browser transport. A separate deployable service
would add configuration and operational overhead without changing the security
boundary: secret-provider credentials stay server-side either way.

Postgres stores the searchable metadata index and grants, never field values,
notes, passwords, TOTP seeds, or historical secret payloads. OpenBao KV v2 holds
versioned payloads. Reads of list/detail/history metadata do not resolve values.
Password reveal/copy and TOTP-code operations require normal human item access and
return `Cache-Control: no-store`. Updating metadata and external payloads needs
version guards: an interrupted provider write must never publish metadata that
points at missing values. Authorization must precede every provider operation.

Selecting an item resolves its non-secret username through a separate,
human-authorized projection. Only the username and committed version reach the
browser; passwords, notes, and custom fields stay protected. Username copies are
explicitly audited. Display reads leave the mutation lease free for interactive
actions and recheck current authorization and revisions after the provider read.
Explicit copies retain the lease. Neither endpoint populates the metadata
index or browser query cache. Sharing counts derive from distinct explicit
user/team grants already loaded with metadata; a team grant counts as one share.

Durable metadata-only intents correlate accepted writes with their logical
operation IDs. Recovery that resolves a provider operation marker runs only
during explicitly authorized mutations or disclosure;
ordinary metadata reads never fetch payloads. Deletes retain a provider metadata
fence so a delayed write cannot recreate values after deletion.
Nonblocking team vault locks serialize changes across replicas and protect folder
assignments and grant revocation. Rollout and membership are checked before
lease admission and access is rechecked under the lease. Contention returns
typed `vault_busy`, distinct from `version_conflict`; the client uses at most
three attempts with jittered exponential backoff and traces the retry count. Journal
publication locks the actual publisher's membership row until the intent commits,
serializing publication with membership revocation. If revocation already committed, publication
fails without leaving an unseen intent. Every disclosure shares a post-provider-I/O
access check, so a lost lease cannot return values after access was revoked. A
denied recheck records `post_io_access_denied=true`; verification codes also require
the same active enrollment generation.

Each TOTP setup uses a unique enrollment key and journals its identity before
contacting OpenBao. Replacement switches the active pointer only after setup;
activation and enrollment removal compare the authorized metadata revision so a lost
lease cannot let an older request override a newer enrollment decision.
Removal and item deletion retire enrollments. A tracked worker quarantines retired
and abandoned enrollments under the team lease, then erases them after 180 seconds,
preserving the active generation. Never-erased enrollments and initial quarantine
receive priority over acknowledged hourly repeats in each bounded batch. Erasure
acknowledgement is explicit; journal tombstones remain indefinitely while the
namespace exists. Retained tombstones schedule hourly erasure retries even after
success, covering arbitrarily delayed provider completions
after a lost database lease. The grace covers the 60-second runtime token, a
provider request bound of at most 90 seconds, and clock margin. Hosted OpenBao
must enforce that bound and synchronized clocks with JWT leeway disabled.

## Team ownership and deletion

Items belong to the team; `Record.user_id` records the immutable creator. New human items
include a team Edit grant unless `private=true`. Items created by an agent teammate receive
only an Edit grant for the agent's owner (`GranteeKind::User`) and the revocable creator
Agent Edit grant — never a default team grant — and the agent's owner may manage them
(share, delete, and review agent access) alongside team administrators. Updates preserve
grants; sharing replaces grants explicitly. Current human team administrators can view, edit,
delete and change access to private items after their creator leaves. `canManage`,
`canEdit` and `sharedWithTeam` are actor-specific response fields, never stored
authority. `canEdit` reflects current edit grants, management rights, or administrator access; a view-only
recipient can reveal/copy but cannot edit fields or verification-code enrollment.
Edit recipients can edit without creator/administrator grant-management privileges.
Private means no team grant; direct recipients and administrators may retain access.

Membership removal and account deletion do not erase items, transfer creators or
create Passwords lifecycle journals. Every access uses current membership, and
post-provider-I/O rechecks prevent values returning after revocation. Ordinary
membership compensation stays unchanged.

Team deletion invokes the existing owned-entity cleanup preflight before ordinary
entity/session/billing side effects. Authoritative empty metadata means no vault
RPC or provider work. The caller rechecks emptiness under the existing vault lease
and retains its opaque guard in `ClearedTeam` through ordinary team deletion, so a
first create cannot race the proof. If data appears under that lease, release it
before DSS takes the same lease for namespace purge. Any retained item or tombstone requires
the trusted internal team purge, independent of user rollout. Absent provider
configuration or failed purge blocks ordinary team cleanup. Namespace erasure precedes metadata purge; incomplete
erasure retains retry identities and the closed-team fence. A finished purge
records `purged_at` on the fence, so a retried team deletion (a later deletion
step failed) returns at once without the provider; a closed team never requests
a new setup, so no write recreates a namespace after the purge.
A vault whose automatic setup never finished and that holds no item, intent or
verification-code seed is the exception: purge asks the provisioner whether the
setup created a namespace and erases it if so, but when the provisioner cannot
answer it closes the fence and deletes the metadata anyway (`passwords.team.purge`
outcome `namespace_unverified`). A namespace such a setup created partly stays
at the provider, holding no values: it is the `team-<id>` namespace of a team
whose closed-team fence outlives its `team` row, and the lifecycle role setup
writes first can still erase it.

Human admission evaluates `enable-passwords-v1` for the authenticated user through
the shared strict feature_flags transport, matching frontend discovery. Disabled,
missing or failed evaluations deny the request; provider configuration is still
required. Local composition explicitly enables the user flag. No service identity
is evaluated.

The bounded explicit-item and TOTP cleanup jobs, reconciliation and trusted internal
team purge run independently of flags. Empty maintenance passes do no provider work
and need no provider configuration. Retained erasure work checks provider readiness
and preserves retry journals on failure. No person-erasure queue or per-person fence
is used.

## OpenBao

Use OpenBao, not the BSL-licensed Vault distribution. A namespace per team
isolates engines, policies, and tokens. Within it, `passwords` is the KV v2
mount and `totp` the TOTP mount; item UUIDs identify KV keys and enrollment UUIDs
identify TOTP keys. The provider chooses
the namespace from the authenticated team's identity, never a caller-supplied
provider path. The bootstrap script provisions mounts and JWT roles idempotently.

Macro-issued JWTs use a dedicated audience, short expiry, and a team claim bound
by the namespace's JWT role. They are ES256, signed by an asymmetric KMS key
only the document storage service's role may use; no private signing key exists
outside KMS, and the JWT mounts trust only its public key. Value-role policy allows only the required KV/TOTP
paths; the separate lifecycle role permits exact-team namespace read/delete.
The service reuses each team's value-role token in memory until 20 seconds before
its lease ends (never trusting a lease beyond 60 seconds), logging in once per team
at a time. A rejected cached token is replaced by one fresh login and the operation
is retried once; a freshly issued token that is denied is a policy failure and is
not retried.
Runtime tokens cannot create namespaces, policies, or auth roles. A
separate provisioning identity owns those operations; never ship a root token
to the browser or use it for hosted runtime requests. That identity's root
policy (`openbao-provisioner`) may create `team-*` namespaces and their pinned
mounts, keys, policy and roles, but cannot read values, delete, or write root
policies. DSS holds it: its provisioner logs in at `macro-provisioner` with a
JWT from the same KMS signing key as its team logins. A team's first write asks it to create what
is missing; a namespace that existed and vanished is recorded for recovery, never
recreated (`crates/passwords/passwords` AGENTS.md). Agents may become typed
grantees later, but v1 exposes no agent tool, requests, approvals, or agent UI.

OpenBao's encrypted storage barrier provides envelope encryption. Namespaces are
authorization boundaries; they do **not** imply independently revocable team
encryption keys. Hosted deployment requires KMS auto-unseal and a reviewed
per-team envelope/key lifecycle before claiming per-team key isolation or BYOK.
Never represent an unimplemented encryption layer as shipped protection.

## Disclosure and auditing

Reveal/copy, history, username and TOTP codes require normal authenticated human
item access, without a separate reauthentication step. Session origin alone is
insufficient: fresh authoritative `User.isAgent=false` is required even when agent
claims are absent. Missing classification fails closed. Direct recipients must be
canonical current human members; team grants never admit an agent account.

These human-only endpoints are excluded from SDK entity wrappers and agent
capabilities in v1. Generated OpenAPI contracts describe the HTTP API.

Secret wrappers redact debug output and zeroize application-owned plaintext on
drop. HTTP buffers and browser memory cannot guarantee immediate erasure: keep
their lifetime short and never persist values in browser storage. Traces contain
only opaque IDs, operation names, counts, and audit correlation. Provider error
bodies, item names, values, and TOTP material must never become log attributes.
The `openbao_client` wrapper calls only the generated mounted OpenBao API. It
retains typed provider causes and secret-wrapped messages while ordinary error
formatting, source chains and tracing expose only safe categories. The adapter
maps those causes to sanitized domain failures; only a true CAS mismatch becomes
a version conflict.
OpenBao's audit device and Macro's activity records complement each other; a
failed audit write must not silently produce an unaudited disclosure.

## Live metadata over GraphQL

The web app reads vault **metadata** as GraphQL entities in its normalized
cache (`crates/graphql/graphql_passwords`, `GraphqlUser.passwordVault(id)`): items,
folders, human grants, the viewer's favorites, credential-use pins and agent
access requests. A vault's id is its team's id today; the field shape leaves
room for other vaults. Every resolver calls the `passwords` domain services as
the viewer, so rollout, membership, grants and administrator policy are the
REST routes' own, and only a person's own session (`CredentialOrigin::Session`)
gets a vault.

The normalized cache keeps every record, and every queued mutation's
variables, on the device. So nothing that carries a secret is a GraphQL type,
field, argument or payload: saving values, TOTP seeds and imports stay REST
writes that put their returned metadata in the cache, and reveal, copy,
usernames, codes, history and activity stay REST reads with `no-store`.
`complete_graph`'s passwords SDL test pins every vault type to an exact field
list and rejects secret-like names on any `Password*` type; an ast-grep rule
keeps secret-bearing types out of `graphql_passwords`.

Committed metadata changes publish id-only hints to `macro.password_vault`,
keyed by vault, after commit and best effort (`VaultChangeSink`). Each DSS
process fans them out to subscribers (`crates/passwords/password_realtime`), and
`passwordVaultUpdates` re-reads every id as its subscriber: an entity it can
see, or a cache deletion when it no longer can, so a revoked grant removes the
item live. Losing the vault ends the stream. Hints are not replayed, so a
client re-reads the vault after the subscription's first (empty) payload,
which says it is listening, and again after every resubscribe. Private favorites
publish nothing.

Rollout: `macro.password_vault` must exist in each cluster before a DSS that
consumes it deploys. A missing topic only turns live updates off: DSS starts,
reads and writes work, its consumer retries with backoff (5 s doubling to
5 min, one error log then warnings), and clients still re-read on subscribe.

## Logos

Browsers fetch authenticated Macro image-proxy `/logos?domain=…` responses.
The initial request uses HTTPS `/favicon.ico`; bounded redirects may use HTTP
or HTTPS and other paths. Every hop checks public IPs before requests and at
DNS resolution. Fetches bound time and body size and reject non-raster media.
A bounded in-memory cache stores public logo bytes only; eight shared semaphore
permits cap concurrent cache-miss fetches while cached reads need no permit.
Unavailable or refused logos display the item's letter tile. No browser calls
an external icon service.

## Operations

Local development runs an isolated, loopback-bound single-node OpenBao in normal
server mode with single-node integrated Raft on a named Compose volume per instance.
Startup initializes a new vault once and unseals it automatically using a generated
32-byte static seal key. Raft storage, the seal key, and bootstrap credentials
live together on the local volume and stay outside git; application services
receive only the alias of their LocalStack JWT signing key. Container and stack restarts
preserve values, history, TOTP seeds, namespaces, and JWT configuration. The
[local bootstrap](../../infra/local/openbao/README.md) provisions each team
idempotently without replacing stored values. Keep the vault volume and its seal
key together when backing up or moving an instance; stack init snapshots omit the
vault. Use Compose restart or recreation without deleting volumes to preserve the
whole instance; xtask up/down can reset metadata or remove volumes. Never use this
local seal or bootstrap identity in a hosted environment.

Hosted dev and production require explicit configuration and provisioning:
TLS, KMS auto-unseal, persistent replicated storage, backups with restore drills,
restricted networking, least-privilege runtime identities, durable audit storage,
rotation, and monitored availability. This change does not deploy OpenBao or
alter production. Disable discovery until the backing environment is ready.
Provision team namespaces explicitly before use. Namespace erasure uses a separate
parent JWT role, `auth/macro-lifecycle/role/team-<team-id>`, bound to the lifecycle
subject/audience and exact team claim. Its token, through the templated `passwords-lifecycle`
policy keyed on the team claim, may read/delete only that team's
namespace and expires within 60 seconds; the normal values role gains no parent
privileges. Local bootstrap provisions it idempotently. Hosted deployment must
provision the same role before deploying this deletion path; missing roles fail
loudly. Hosted dev provisions the namespace, mounts, policies, and both JWT
roles with the [hosted provisioning procedure](../../infra/openbao/README.md),
which shares the local bootstrap's logic. Runtime services never receive the
bootstrap token. OpenBao DELETE begins
asynchronous erasure, so the adapter confirms namespace disappearance before
acknowledging success and removing vault metadata. Closed team identities remain
fenced against delayed senders.

Future work includes independently managed team envelopes/BYOK, end-to-end
encrypted private items, provider adapters, and agent grants with explicit
approval policy. Those features change the trust or authorization model and
require separate review.

## Importing exports

The browser parses supported unencrypted exports locally and submits normalized
items to `POST /passwords/teams/{team}/imports/{import_id}/items`. The UUIDv7
`import_id` stays stable across batches and retries. Requests include `format`
(`one_password_pux`, `one_password_csv`, `bitwarden_json`, `bitwarden_csv`, or
`bitwarden_zip`), a
`target` (`new` with a name, `existing` with `folderId`, or `root`), `private`,
source `folders`, and `items`. The server requires the same human session,
per-user rollout, current team membership, CSRF header and private no-store
responses as manual vault creation. The request limit is 4 MiB, with at most
25 items and 200 folders. The browser parser/client limits the full import to
20,000 items; there is no server import quota journal.

Every source key is nonempty printable text of at most 200 bytes. SHA-256 of
`import_id || namespace || key` supplies the random bits of deterministic UUIDv7
ids; the timestamp comes from `import_id`. Separate `item`, `folder` and `target`
namespaces prevent collisions between resource types. The new target uses an
empty key. Each batch includes its referenced source folders and ancestors,
parents first, nested under the target. Ensuring an existing folder preserves its
current name and parent.
Existing-folder targets must belong to the current team. Creation retains the
vault limits of 500 folders per team and eight levels including the target. A
folder-phase failure returns a batch error; already ensured folders remain
available for retry.

Each item reuses the ordinary create validation, durable intent, provider write,
reconciliation, grants and audit path. New items receive the team Edit grant
unless `private=true`. The outcome is `created`, `already_present`, or `failed`,
with a fixed `errorCode` for failures and an `itemId` when creation completed.
Item lease contention uses `busy`, so the client can retry those items. Optional
TOTP setup runs through the ordinary enrollment path with a check under the lease
that preserves an already enrolled seed. A TOTP failure retains the created item;
retrying with the same source key finishes enrollment without writing the item
again. Other item failures do not abort the batch.

One admitted team lease covers folder setup and the bounded item futures. Each
item checks current membership when it starts, then completes create and TOTP in
order. Concurrency is capped by the measured `IMPORT_CONCURRENCY` and the
repository's pool capacity minus the lease connection. Completed results are
restored to input order before counts and audit are recorded. The futures are
not detached: cancellation or panic drops them and the guard. Normal completion
awaits lease release before the counts-only audit. Other writers receive `busy`
for this continuous batch window; the measured concurrent window is shorter
than the sequential batch's total lease hold time. The team lock still protects
the same team-wide invariants.

`password_import_activity` stores counts and format for each completed batch
attempt, including attempts without successful items. Its team foreign key
cascades on deletion, and explicit vault purge removes its rows after namespace
erasure. No item names, URLs, source keys or secret values enter this audit.
The `passwords.import.batch` span records team/import ids, item, folder and
outcome counts, effective concurrency, and an `audit_failed` boolean. Item spans
are direct children of the batch; `passwords.lease.hold` records the actual
guard lifetime. Batch audit failure preserves the
per-item results; the team foreign key removes audit rows racing team deletion.
Import request types have no Debug implementation, and all errors have fixed text.
