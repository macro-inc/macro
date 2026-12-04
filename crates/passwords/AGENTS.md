# passwords

## What it is

Team credential vault hosted by document_storage_service. Postgres stores metadata
and grants; OpenBao stores credential values and TOTP keys. Server-side decryption
means this is a Macro-managed team vault.

## Start here

- `src/domain/models.rs`: public DTOs, zeroizing sensitive values.
- `src/domain/service.rs`: human membership, grants, administrator policy and retry recovery.
- `src/domain/ports.rs`: provider, metadata, lock and per-user rollout ports.
- `src/outbound/openbao.rs`: team JWT login, KV v2 CAS/history, TOTP.
- `src/outbound/openbao/signer.rs`: `LoginSigner` signs every login JWT (team,
  lifecycle and provisioner; one ES256 key and issuer) through the `JwtSigner`
  seam: `KmsJwtSigner` in deployed and local stacks, `LocalJwtSigner` in tests only.
- `src/outbound/vault_setup/openbao.rs`: `OpenBaoVaultSetup`, the scoped
  provisioner run inside DSS (Rust port of `infra/openbao`'s `provision_team`).
- `src/outbound/postgres.rs`: metadata index, durable intents and transaction-scoped locks.
- `src/outbound/postgres/update_record.sql`: guarded update that locks the row by
  primary key and updates it by ctid (a Tid Scan; no team-wide index scan under
  stale statistics). `test/update_plan.rs` pins the plan. A concurrent change after
  the statement snapshot is not re-checked, so every writer of a live item must
  bump `revision`.
- `src/inbound/router.rs`: authenticated human routes, CSRF header, private no-store responses.
- `src/domain/agent.rs`, `src/domain/agent/service.rs`: bounded agent vault API
  (closed Login/API selectors, Agent grants, standing approval, requests, TOTP lifetime).
- `src/inbound/agent_router.rs`: agent routes at `/passwords/agent/teams/{team}` and
  the human review routes; `src/outbound/postgres/agent.rs` their storage.
- `src/domain/agent/credential.rs`, `src/domain/agent/service/credential.rs`: the
  pinned credential use and the runtime's credential fetch.

## Scope

Owns password item entities, folders, grants and activity, and the agent vault API
the agent platform's `secrets` capability calls. No agent tools or UI.
Do not add plaintext values to any metadata record, errors or tracing fields.

## Checks

- `cargo test -p passwords` with a migrated disposable MacroDB, `SQLX_OFFLINE` unset.
- `cargo check -p document_storage_service` verifies composition and OpenAPI registration.
- `just prepare_db` refreshes root SQLx metadata after query changes.
- `python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'`
  verifies real OpenBao namespaces/JWT/CAS/TOTP; see its README for local settings.
- Drain pool connections between independent lease assertions in database tests:
  SQLx queues rollback on transaction drop. Use a completion barrier, never sleeps.
- Run the opt-in `import_performance` test with `PWCONC_MODE=after`, explicit
  disposable OpenBao settings, and `DATABASE_URL` pointing to the local
  `macrodb_pwconc` scratch database. It exports to the existing local collector
  and prints timing, pool pressure, token retry counts and trace IDs. Use a
  JSON-file Docker log driver for the fixture: journald can rate-limit its
  redacted audit events during the sweep. Reproduction and audit summarization:
  `src/outbound/postgres/import/test/benchmark.md`.

## Gotchas

- Human admission evaluates `enable-passwords-v1` only for the authenticated user.
  Missing, disabled or failed evaluations deny requests; no service identity is evaluated.
  Local composition explicitly enables the user flag. Provider configuration remains required.
- Cleanup, reconciliation and trusted internal team purge never evaluate flags.
  Empty maintenance passes need no provider configuration; retained erasure work checks
  provider readiness and keeps its journals on failure.
- Require session origin and authoritative `User.isAgent=false`; session-shaped
  agent accounts never gain access through direct or team grants.
- Keep `Record.user_id` as immutable creator. New items get a team Edit grant
  unless `private=true`; updates preserve grants. Current human team administrators
  can access and manage private items after creator departure.
- Derive `canManage`, `canEdit` and `sharedWithTeam` only in `ItemView` responses; never
  persist actor-specific capabilities in metadata or write intents.
  `canEdit` uses current edit grants or administrator access; management remains
  creator/administrator-only, and view grants still permit reveal and copy.
- Favorites are private human preferences in `password_item_favorites`, projected
  in one bounded lookup for list/match responses and one for detail. PUT/DELETE
  `items/{item}/favorite` needs view access, no credential lease, version change
  or shared Activity entry. Initial create/import seeds only the creator's star;
  later credential saves never seed again. Item soft deletion clears preferences;
  physical item deletion and member removal cascade through foreign keys.
- Mutations require `X-Macro-Passwords: 1`; responses use `private, no-store`.
- Missing provider username slots resolve as empty strings; malformed values still
  fail. Username spans record `empty`, `present` or `failed`; HTTP failures warn
  with fixed error codes and status, never values.
- Username GET and audited username-copy POST resolve only the current committed
  identifier with normal human view authorization. Recheck access and revision after
  the provider read; never reconcile or return passwords, notes or custom fields.
  Automatic username GETs hold no mutation lease; explicit username-copy POSTs do.
  Reveal/copy, history and codes use normal authenticated human item access.
- `PasswordService::list_page` pages visible metadata for live views: by
  lower-cased name, or with a search by the vault ranking (contains, then
  resemblance, then closeness, then newest), with kind, folder subtree, favorites
  and managed filters (`outbound/postgres/page.rs`). The opaque `ItemCursor`
  carries the last row's sort key (rank and id), not just its id, so a page
  resumes in place after that item changes; a cursor from another search is
  `Invalid`. `vault_item` and pages return each item's `creator_id` and its
  human `grants` (from the record already loaded; show them only when
  `view.can_manage`).
- `crates/graphql_passwords` is the GraphQL consumer of these metadata reads
  for the web's normalized cache. It calls only this service: `list_page`,
  `vault_item`, `vault_member` (admission alone: rollout, a human account,
  membership), `folders`, the folder and sharing writes, and `move_item`,
  which files an item under the item lease with edit access (as the REST
  PATCH move does) and changes nothing else. It never names a value-bearing
  type (`rust-passwords-graphql-no-secret-types`).
- Every committed metadata change calls `VaultChangeSink::publish` with ids only
  (`VaultChange`): item writes, deletes, shares, credential-use clears, TOTP,
  disclosures (they move `lastUsedAt`), folders, imports and agent access. Publish
  right after the step that commits (a save, `save_reconciled`, TOTP activation),
  before any later step that can fail (audit, provider erase or read), so a change
  that committed is never left unannounced. A staged intent is not visible
  metadata and publishes nothing; whoever reconciles it publishes. Private
  favorites publish nothing. Publishing never fails or waits for the change.
- `create_folder` takes an optional client-minted UUIDv7 id; resending it returns
  the folder already there. `delete_folder` returns the deleted subtree and the
  items it unfiled.
- `AgentVaultService::grant_target` / `grantable_items`: a reviewer (own rollout)
  may grant an agent the directory admits to the team now (enabled, live computer)
  the items they manage; any other agent is `NotFound`.
- Derive `shareCount` from distinct grant `(kind,id)` pairs already loaded with each
  record. Count a team grant once; do not fetch grants per list row or expand members.
- UUIDv7 `operationId` is stable across create/save retries. Pending metadata intents
  reconcile accepted provider writes after a lost response. Team vault locks serialize
  folders, grants and reveal with edits and deletion across replicas. Shared domain
  admission checks rollout and membership before any user lease; item access is
  rechecked under the lease. Contention returns typed `vault_busy`, distinct from
  `version_conflict`; clients retry only contention with a bounded jittered backoff.
- Every OpenBao call uses `openbao_client` generated API methods. Keep provider
  causes typed there and map narrowly to sanitized domain failures; never put
  response bodies in Debug, Display, error sources or tracing.
- Team namespace is `team-{uuid}`, KV mount `passwords`, TOTP mount `totp`;
  JWT role `macro/passwords-service` binds issuer, audience, subject and team ID.
- Login JWTs are ES256, from one `LoginSigner` that DSS shares between
  `OpenBaoProvider` and `OpenBaoVaultSetup`. `KmsJwtSigner` hashes the
  signing input locally, sends only the SHA-256 digest (`MessageType::Digest`),
  and converts KMS's DER signature to JWS `r || s`. There is no fallback signer
  and no private key in config: `PASSWORDS_JWT_KMS_KEY_ID` is a key ARN, an alias
  only locally. One `Sign` per real login (`passwords.jwt.sign` span), so the
  token cache bounds KMS calls to about one per active team per 40 seconds. The
  provisioner reads the key's public half with one `GetPublicKey`
  (`passwords.jwt.public_key` span), cached for the process.
- Value calls reuse a team's service token (`outbound/openbao/token_cache.rs`): one
  login per team per lease (clamped to 60 s), single-flight (waiters get the
  failed login's error), refreshed 20 s before the lease ends. Idle slots are LRU-evicted past
  1024 teams; a slot with a caller is never evicted. A 401/403 on a cached token
  replaces it once and re-runs the whole operation, so every `with_session`
  closure must be safe to re-run. A denied fresh token is policy: no retry, no
  eviction. `passwords.openbao.authenticate` spans mark real logins only;
  operation spans carry `cache_hit` and `token_retry`. Lifecycle (namespace
  purge) logins are never cached.
- A missing namespace at team login (and only there) is `Error::NotProvisioned`,
  authenticate span `outcome=not_provisioned`. `reconcile`, every write's first
  provider call, hands it to `domain/service/vault_setup.rs` behind the
  `VaultSetup` port; DSS is the provisioner's only caller.
  - DSS composes `OpenBaoVaultSetup` whenever OpenBao is configured, and
    `NoVaultSetup` otherwise: then it stays 409 `vault_not_provisioned` and
    nothing is recorded.
  - `OpenBaoVaultSetup` logs in per call at root `auth/macro-provisioner/login`
    (role `provisioner`) with a JWT from the shared `LoginSigner`, `sub` and
    `aud` `macro-openbao-provisioner`, 60 s, no `team_id`. It is
    `provision_team(overwrite=False)` step for step: redacting audit check, the
    lifecycle role before the namespace, then mounts, KV config, `macro` auth,
    JWT config (exactly DSS's own KMS public key, `ES256`), policy and role; it
    writes only what is missing, re-reads on 5xx and OpenBao's race messages
    (`Cause::PathInUse`, `Cause::NamespaceBusy`), and a differing piece is
    `Incompatible` with nothing written. A lifecycle role written by the
    earlier per-team script (`user_claim=sub`, policy
    `passwords-lifecycle-<team>`) counts as ready. Keep it in step with the Python and
    with `render_provisioner_policy`, which pins every value it sends (numbers
    as strings). Every other failure, including a denied login on a vault whose
    provisioner mount isn't bootstrapped, is `Unavailable` for the resume
    worker's backoff. `deadline` bounds the call; past it no namespace is
    created. Span `passwords.vault.provision` (`outcome`, `piece`,
    `created_count`, `created_pieces`); `passwords.vault.namespace_exists`.
  - The team's first write records `password_vault_setup` = `setting_up` and asks
    the provisioner for up to 8 s under the team lease, then the same save goes on.
    A timeout answers 409 `vault_setting_up` after releasing the lease explicitly
    (a dropped lease waits for its connection's queued rollback); later writes get
    it at once and the DSS resume worker (`resume_vault_setup`, 5 s, row backoff)
    finishes. `vault_setup_failed`: an incompatible existing piece. Never retried.
  - Drift: a missing namespace for a `ready` row, or for a team with items,
    intents or enrollments (`has_vault_values`; folders don't count), is
    `vault_needs_recovery` and is never recreated. Closed teams are never set up.
  - The row stores the requesting write's trace id (opaque); the resume span
    records it as `requested_trace_id`, so a worker-finished setup is findable
    from the write that asked for it.
  - The row holds no item, body or credential. It counts in `has_team_data`, so
    team deletion purges; purge skips erasure only for an unfinished setup whose
    namespace the provisioner reports absent.
  - `GET /passwords/teams/{team}/vault` reports readiness to members
    (`not_started|setting_up|ready|failed{incompatible|needs_recovery}`) and
    never starts a setup.

Run the ignored Rust provider and import tests against a disposable local OpenBao with
`PASSWORDS_TEST_OPENBAO_ADDRESS`, `PASSWORDS_TEST_OPENBAO_SIGNING_KEY` (P-256
PKCS#8 private PEM file path), `PASSWORDS_TEST_OPENBAO_PUBLIC_KEY` (public PEM file path), and
`BAO_TOKEN` and `DATABASE_URL` set explicitly: `cargo test -p passwords -- --ignored`.
The test creates synthetic team namespaces with the local bootstrap script.

Vault writes, protected disclosure and username-copy actions hold a nonblocking
team-scoped advisory lease. Automatic username reads use a revalidated committed
snapshot; metadata reads hold no leases and fetch no values. Keep the metadata-only operation
journal: it prevents operation ID reuse from creating unaudited secret versions.
KV deletion advances CAS and destroys values while retaining provider metadata;
this fence prevents delayed pre-delete requests from recreating credentials.

TOTP setup stages a unique enrollment UUID before writing its seed. The active
pointer changes atomically only after setup succeeds; replacements and removals
retire prior generations. Activation and user removal compare the authorized
metadata revision before changing any enrollment, so a sender that loses its lease
cannot replace or remove a newer generation. Unconditional retirement is restricted
to deletion tombstones. DSS runs the tracked cleanup worker every minute.
Under the vault lease, the first cleanup pass quarantines an unreferenced generation
for 180 seconds. Later passes erase it and retain its journal tombstone for hourly
repeated erasure, covering responses or senders that resume after losing a lease.
A live item's current active pointer always excludes its generation from cleanup.

Configure OpenBao's maximum request duration at no more than 90 seconds and service
tokens at a 60-second maximum TTL with JWT validation leeway disabled. Keep hosted
clocks synchronized. Do not shorten the 180-second quarantine without reviewing
those provider bounds. Retain journal identities; acknowledging deletion does not
prove a suspended sender can never resume.

Construct one shared `PgRepository::new(pool)` for the service. Its nonblocking
admission semaphore limits lease transactions to half the pool and leaves capacity
for metadata queries. Every full-record save checks both provider version and
metadata revision, so losing a lease cannot restore stale grants or TOTP pointers.

## Agent vault API

- Agents authenticate with their own user API key (`CredentialOrigin::UserApiKey`
  only) and an untrusted `X-Macro-Agent-Session-Id` UUIDv7 wake. Admission order:
  `AgentDirectory` lookup (unknown caller → `404`, failed lookup → `503`), then
  both `enable-agent-teammates` and `enable-passwords-v1` in the per-user snapshot of
  the agent's responsible human, never the agent's own, because rollout targeting
  never matches an agent account (off, missing or failed → `404`), then directory
  admission: enabled, live computer, path team (`403 invalid_agent`), wake
  (`400 invalid_session_attribution`), provider configuration presence (`503`),
  and only then catalog, policy, kind and provider I/O. An unknown caller and a
  disabled rollout share the `404`, so a non-agent learns nothing about rollout.
  Authority is rechecked after provider reads (disclosure, codes and an update's
  own read); writes are authorized when staged and are not retroactive. Body
  errors surface only after admission.
- The directory is `team_agents` admission, composed in document_storage_service
  (`outbound/agent_directory.rs`): an admitted agent teammate is enabled with a
  live computer, on its own team, owned by its creator or, once the creator's
  account is deleted, its team's owner (as the teammates rollout); a failed
  read is `Unavailable` (`503`), never admission.
- Human review routes require the reviewer's own snapshot of both keys; request
  event delivery, like the other vault jobs, evaluates no flags.
- `GET /passwords/teams/{team}/agent-access-requests` lists, on items the
  reviewer may manage (an admin's whole team, or the items a member created):
  the pending queue by request id; with `itemId`, every agent's state on that
  item by agent id; with `agentAccountId`, that one agent's pending requests
  and current Agent grants on every managed item by item id (`agent_access`:
  the grants GIN index plus the team's pending-queue index). Both parameters
  together are `400`.
- Use requires `G && (C || A)`: a current Agent grant, plus creator attribution or
  standing approval. Human, team and folder grants never count. A creator whose
  grant was revoked is `not_granted` even with a pending request.
- Agent grants live in the item's `grants` JSON as `kind: agent`. Human sharing
  rejects them as input, preserves them, and never lists or counts them.
- Agent create/update intents retain the agent, wake and action; reconcile commits
  metadata, that audit and intent completion in one transaction
  (`save_reconciled`), whoever reconciles. Agent TOTP setup retains the same on
  the enrollment and audits in the activation transaction. An operation id names
  one action and one item.
- Each agent use case runs under one 30-second `timeout_at` deadline from handler
  entry, after key extraction; reading the request body in axum is outside it, and
  it is no whole-network guarantee. Expiry is a sanitized `503`.
- Verification codes carry `validForMs` from the bracket `[t0 - 2s, t1 + 2s]`
  fitting one 30-second window; the 2 seconds is an operational provider/vault
  clock assumption, not a measured generation time.
- Committed request events go through `password_agent_access_events` (reviewers
  and item name frozen at commit, deferred with backoff on failure): reviewers get
  a `password_access_requested` inbox notification, the agent a private
  `passwords.access_request.resolved` hint on `macro.passwords`.
- The credential fetch (`POST items/{item}/credential`) has the clipboard's authority,
  `G && (C || A)`: an item the agent created needs no review, any other the existing
  reviewed grant. **Decision (changeable):** no separate credential review.
- An item's credential use (`{hosts, scheme}`: 1-5 lower-cased hostnames, exact or one
  leading `*.`; `bearer` or `{header}`) lives in `password_item_entities.credential_use`,
  never in metadata or grant JSON, whose parsers reject unknown fields in deployed
  binaries. An agent pins it without review on create, update or its first fetch
  (**decision, changeable**); after that agents cannot change it (`forbidden`). Agent
  search hits and write results show it as `credentialUse`; humans see it on item views and clear it with
  `DELETE items/{item}/credential-use` (edit access, audited as `update`, which deployed binaries can list).
- The fetch needs `x-macro-credential-delivery: 1`; without it the route answers the
  same `404 not_found` as the feature being off, before any admission. The runtime's
  script relay always drops that header. Admission is the other agent routes' order
  (directory lookup, rollout on the responsible human, directory admission), with
  attribution in place of the wake: exactly one of the wake header
  or `x-macro-agent-run-id` (a UUIDv7 the process mints at start, accepted up to 30
  days old). Each fetch is one `agent_credential_fetch` audit row (item version, wake or
  run; never a value) within `FETCH_LIMITS`, 120 an hour per agent and item, counted on
  the activity primary key. Span `passwords.agent.credential`.
- Any save of an existing item (its deletion fence included) and any revoke commit a
  `password_agent_credential_events` row per agent concerned, delivered as a private
  `passwords.credential.changed` hint (`teamId`, `itemId`) on `macro.passwords`.
  Directory removal and flags off refuse the fetch with no hint.
- Credential requests (`domain/agent/credential_request.rs`,
  `service/credential_request.rs`, `outbound/postgres/credential_request.rs`): an
  agent asks a channel it is in, never another team's (`AgentChannels`), for a `need` (+ optional `host`,
  `purpose`; untrusted text, never logged or traced) via `POST credential-requests`;
  one `open` request per (team, agent, channel, need, host) (partial unique index),
  24 h to `expired` (read-time, marked lazily before a new ask), creations capped by
  `REQUEST_LIMITS`. Members who are current participants of its channel (anyone
  else gets `not_found`) answer on the card (`/passwords/teams/{team}/credential-requests/{request}`
  GET, `answer {itemId}`, `decline`; `canAnswer` is per viewer: open, and an admin,
  the agent's responsible human, or an item creator): under the item lease a manager (creator or admin)
  grants Agent View + approval through `transition` (`answered`), the agent's
  responsible human otherwise opens the ordinary reviewed `request` (`pending_review`),
  anyone else is `forbidden`. The card settles in that same transaction
  (`CardSettlement`; a card no longer open is `version_conflict`), and its audit rows
  carry `source='channel_card'` and the channel. A `pending_review` card follows its
  vault request: the `transition` that approves or denies it settles the card
  `answered` or `declined` (`settle_reviewed`). The agent's state names the item only
  once `answered`. `password_agent_credential_request_events` carries
  `created`/`answered` to `macro.passwords` with the enqueuing request's `traceparent`,
  which each delivery adopts; the item value never passes through.
- **Rollout prerequisite:** released v1 binaries reject `kind: agent` grant JSON,
  even with the flags off. Before the first Agent grant is written, every binary
  that reads password records must include this change, and the rollback target
  must be one that does.

## Agent runtime contract

What an agent runtime must do with `macro.passwords.forAgent(team, { wake })`
(`packages/sdk/src/entities/passwords/`). The SDK classes stay `@mcp-exclude` and
carry no `@routing`/`@agent`, so code mode neither lists nor loads this area; a
platform change that gives agents their own authority turns this section into
those tags and a code-mode catalog entry.

- **Prerequisites:** the agent's own user API key (code-mode credentials,
  `MacroApiJwt` or `ScopedMacroApiJwt`, are refused); `enable-agent-teammates`
  and `enable-passwords-v1` on its responsible human's account; admission as an agent
  teammate (`team_agents`: its team, a human who answers for it, a live
  computer); and a fresh UUIDv7 wake per wake, never reused.
- **Vault first:** on a sign-in wall or a missing credential, `vault.search(query)`
  before asking a person. It lists team-shared items, items granted to the agent and
  items it created, metadata only. An item neither shared with the team nor granted to
  the agent never appears; one made private later stays visible while the agent keeps
  its grant.
- **Status:** `access.status` is `usable` (use it), `request_access` (ask first) or
  `pending` (asked, undecided); use fails `pending` only while a request awaits review,
  otherwise `not_granted`. `grantPermission` names the current Agent grant, which is no
  authority on its own: after an approval-only revoke it stays while use is refused.
- **Request:** `item.requestAccess(permission)` (`view` or `edit`) asks the human
  creator and the team's admins, deduplicated per item and agent while pending:
  asking again returns that request unchanged, with its original permission. Then
  wait for `passwords.access_request.resolved` (`teamId`, `itemId`, `requestId`,
  `status` `approved | denied | revoked`), a hint that grants nothing, or read
  `item.accessRequest()` sparingly; its state is the truth.
- **Ask people:** when nothing in the vault fits, `vault.requestCredential({channel,
  need, host?, purpose})` asks a channel the agent is in; wait for
  `passwords.credential_request.answered`, then `request.refresh()`: `answered` means
  its `item` is usable, `pending_review` means wait for the item's access request.
  Never ask for a value in a message.
- **Denial:** on `denied` or `revoked`, tell the person and stop; never retry. A
  denial blocks new requests for an hour, and new requests are limited to 20 an hour
  per agent and team (`REQUEST_LIMITS`).
- **One field:** `item.disclose(selector)` returns one login (`username`,
  `password`) or API (`key`, `secret`) field for immediate use. Hand `value` only to
  a sink the runtime supplies (the SDK has none); never put a value or code in chat,
  messages, documents, logs, errors, program results or model context.
- **Verification codes:** `item.verificationCode()` returns `code` and `validForMs`.
  Hand `code` only to the runtime's sink, like a disclosed value, and never return it.
  It is good for `validForMs` minus the time since the request was sent, rounded up; if
  that is not positive when the code is entered, or the code is rejected, fetch a new
  one. Never cache a code or reuse it. Enrolling a seed (`setVerificationSeed`) needs
  `canSetTotp` (the creating agent with edit) on a Login item.
- **Credentials:** to send a field in requests a script makes (never putting it in a
  script, the environment or model context), the runtime fetches it with
  `POST items/{item}/credential`, `{field, use?}` and `x-macro-credential-delivery: 1`,
  getting `{value, version, use}`. Pin `use` when storing the item (`vault.create` or
  an update) or on the first fetch; `credential_use_required` means neither did. Hold
  the value in memory only, keyed by `version`, for at most 60 seconds (**decision,
  changeable:** revocation takes effect within that bound), drop it at once on
  `passwords.credential.changed` for the item (revokes send it too),
  and inject it only into https requests to a `use` host per `scheme`, redirects off.
- **Create:** `vault.create` stores a Login or API credential only, always with a team
  Edit grant and the agent's own grant; there is no private option. Reuse one
  `operationId` across retries; updates take `expectedVersion`.

## Membership and deletion

- Membership and account deletion never erase items or transfer creators. Current
  membership checks end access while values and creator metadata stay with the team.
- Close team admission under the current lease before namespace erasure; purge
  metadata only after acknowledgement and retain the team fence against delayed senders.
- Use existing owned-entity cleanup preflight: the caller proves empty metadata
  before skipping RPC. Any retained item, intent, enrollment or tombstone requires
  guarded internal team purge. Recheck empty under the existing team lease and
  retain its opaque guard through team deletion; release before RPC if data appears.
  Missing provider configuration or failed purge blocks ordinary cleanup effects.
- Retain bounded explicit item-delete retries and TOTP cleanup journals; jobs
  discover retained work independently of user flags and require provider readiness before erasure.
- Namespace cleanup uses parent JWT mount `macro-lifecycle`, per-team role
  `team-<team-id>` and exact namespace read/delete policy. Require GET 404 to
  acknowledge asynchronous erasure; never use runtime bootstrap credentials.
- Lock the actual publisher's membership row through write-intent publication.
  Recheck username, reveal/copy, history and codes after I/O; denied rechecks record
  `post_io_access_denied=true` and codes require the same active enrollment generation.

## Imports

`src/domain/service/import.rs` imports at most 25 normalized items and 200 source
folders per batch; `src/inbound/import.rs` exposes the session-only 4 MiB route.
Include referenced source folders and ancestors in parent-first order in every batch. UUIDv7 import ids
and opaque source keys derive stable item, folder and target ids. Retries use the
ordinary create recovery path; existing folders retain their current name and
parent, and an existing TOTP enrollment is never replaced by an import.
Per-item failures use fixed codes (`busy` for lease contention, `folder_missing`
when a folder was deleted before that item's create validation); a failed TOTP setup
returns the created item id so retrying can finish enrollment. Admit one team
lease for folder setup and all item futures; recheck membership for each item
when it starts. Validate distinct derived item IDs before sharing that lease.
Keep create and TOTP ordered within each item. Bound concurrency
by `IMPORT_CONCURRENCY` and `Repository::import_capacity` (pool size minus its
lease connection), and return results in input order. Other writers remain
excluded for the whole batch; do not replace the team fence with item locks.
`POST /teams/{team}/items/match` takes up to 500 names in the body (never a
URL), already trimmed and lower-cased by the client, and returns visible
metadata whose `lower(name)` equals one, for the client's duplicate check. Both routes answer a malformed JSON body with the fixed
`invalid_request` failure, never serde's message. Limits (item, folders, batch,
match) are `password_import::vault` constants; don't write them out here.
`password_import_activity` records one counts-and-format entry per completed
batch attempt, including empty and fully failed batches; team purge removes it.
Audit failure preserves per-item results and records `audit_failed` on the batch
span. Await `ItemLock::release` after every item future drains; dropping the
batch cancels its futures and drops the lease. `passwords.import.item` spans
parent to the batch, which records effective concurrency. The
`passwords.lease.hold` span records guard lifetime: normal completion includes
awaited rollback; drop queues SQLx rollback.
The 20,000-item import limit belongs to the browser parser/client.
