# github

## What it is

Backs the GitHub integration used by agent sessions and document storage:
GitHub account linking, the GitHub App install/webhook sync, and the OAuth
link flow, following the hexagonal architecture pattern.

## Start here

- `README.md` and `app-webhooks.json`: the GitHub App's reviewed webhook
  subscriptions, minimum read permissions, full event inventory, and manual
  registration steps. The JSON is a manifest fragment, not live configuration.
- `src/domain/models.rs`: re-exports pull request domain types from
  `github_pull_requests` alongside this crate's own link/installation/sync
  models — most "GitHub" domain types actually live in that crate.
- `src/inbound/github_sync_router.rs`: GitHub App install redirect, OAuth
  callback, and the webhook handler.
- `src/inbound/pull_request_index_router.rs`: the HTTP surface for indexed PRs.
- `src/broker.rs` + `src/domain/models/webhook_delivery.rs`: every verified
  delivery, whatever its event, published to `macro.github_webhooks` for
  subscribers such as routines.
- `src/domain/service/pull_request_records.rs`: storing a pull request's
  record for each source of its installation and pushing it to their members,
  shared by the webhook and `pull_request_tasks.rs`. A coding session's link
  stores records a minute later, through the repository's installation, when
  the session owner has a claim to it (`installation_tokens.rs`'s rule) and
  neither they nor their teams have one yet, and only for the installation's
  sources that have none. The wait keeps the webhook's "opened" notification,
  which only fires on a pull request's first record.
- `src/outbound/github_sync_client.rs`, `src/outbound/github_auth_client.rs`:
  GitHub's own REST/App API clients.
- `src/outbound/pg_github_repo.rs`, `src/outbound/pg_github_sync_repo.rs`: the
  Postgres adapters for links and sync state.

## Scope

- Owns: account linking (`link` feature), the App installation/webhook sync
  (`sync` feature), and the Axum router/webhook verification for both.
  The `installation_claims` feature exposes whether a user has linked GitHub
  and who may see an installation's deliveries, without the rest of the sync
  stack. A personal installation counts only while the account that installed
  it is the one linked.
- Not here: the pull request model, merge rules, and PR listing/service →
  `crates/github_pull_requests`, which this crate re-exports and calls into.

## Boundaries

- Depends on: `github_pull_requests` (ports/schema), `foreign_entity`,
  `documents`, `fusionauth`, `connection_gateway_client`, `macro_service_urls`,
  `notification`/`model_notifications`.
- Used by: `agent_harness_service`, `agent_harness`, `agent_egress`,
  `document_storage_service`, `authentication_service`, `scheduled_action`.

## Recipes

- Add a routine webhook event: review `app-webhooks.json` and `README.md`, then
  apply the registration settings manually after approval. Ingestion already
  publishes any verified installation event; only new PR/installation sync
  behavior needs domain handlers or persistence changes.
- `outbound/code_review_stack.rs` reads complete native stacks with the sync operation's installation token; `domain/service/pull_request_stack.rs` reconciles old and new members under a repository guard, preserving snapshots on failed reads and validating the 1,000-item bound. Require a positive verified repository ID for stack synchronization and resolve case-insensitive stack reads to stored key spellings before exact-key writes, including departed members.
- Native stack writes require explicit scope, use asynchronous direct merge or queue submission, retain pending UUIDs, and distinguish queue admission from merged. Automatic enable/disable forwards `includeStack` through the linked viewer token.
- Add a new GitHub API call: `src/outbound/github_sync_client.rs` or
  `github_auth_client.rs` → the domain service that needs it.
- Merge options read GitHub repository methods, viewer default, native auto-merge and queue state through the linked viewer token; GraphQL writes use the selected method or the queue configuration and refetch confirmed state. Never disable an existing request before enabling another method.
- PR `auto_merge_enabled` and `auto_merge_disabled` deliveries take the generic PR upsert and realtime publication path; `macro.github_webhooks` is the separate all-delivery topic.
- PR enrichment reads GitHub opening time, requested reviewer users, and the base
  repository's default branch without extra API calls. Webhook fallback uses the
  payload repository's default branch only when the base repository omits it.
- Submitted reviews remain timeline comments even with empty bodies and carry
  their review state; pending reviews remain excluded. Comment author ids stay numeric.
- Reconcile review threads through the durable per-PR three-second queue on backfill and PR webhook invalidations; never replay resolution payload state or invent provider event timestamps. Hold the dedicated per-PR guard through the live read and fenced write, retain in-flight invalidations for one follow-up, and record coalesced delivery counts without content.

## Checks

- `cargo test -p github --all-features` (`SQLX_OFFLINE` unset).
- Start local PostgreSQL and Redis first (`docs/development/database.md`);
  `REDIS_URL` overrides the Redis test endpoint. Keep the token-cache race test
  enabled in CI, which provisions Redis.
- `just check` (from this directory) runs `cargo check --all-features`.

## Gotchas

- Request both `pull_requests:read` and `contents:read` for repository-scoped
  diff tokens; GitHub accepts PR metadata with the former alone but refuses
  the diff representation.
- Missing FusionAuth identities/grants require reauthentication; infrastructure
  errors remain errors (outages as `GithubError::Upstream`, below). After OAuth proves GitHub identity, refresh the grant
  before returning an existing link. Reassign every sharer when its grant owner
  is gone, using the old owner as a compare-and-swap condition. Hold the user
  guard then the GitHub account guard through OAuth grant writes and DB changes;
  disconnect follows the same order. Cache tokens by identity and GitHub account.
- A link token GitHub's `/user` accepted is handed out without asking again for
  60 s (`TOKEN_VALIDATION_WINDOW`, per process); rejected tokens are never
  remembered. Connected-app calls read the token on every request.
- Keep lock-pool acquisition and advisory waits bounded at five seconds; only
  the dedicated lock connections use the five-second lock and ten-second
  statement timeouts. Never expire idle transactions while grant writes run.
- Grant replacement is unlink/relink with best-effort restoration. A timeout
  leaves the remote result uncertain; a crash can leave no grant. Preserve
  Macro links so a later verified OAuth attempt can recreate it.

- Webhook signature verification uses `hmac`/`subtle` for constant-time
  comparison — don't swap in a plain `==` when touching
  `github_sync_router.rs`.
- Preserve merge/close actors and timestamps in PR metadata; take `closedBy` only from the closing webhook sender, leave sparse event status unknown, and clear closing details only on confirmed reopen.
- Keep webhook, PR-sync, and gateway-publish spans connected, with the PR record ID and outcome at publication.
- A GitHub or sign-in outage is `GithubError::Upstream`, answered 502/503 by
  `inbound.rs`. Outbound adapters classify it (`github_oauth_client.rs`
  `throttling`/`unexpected_response`, `github_auth_client.rs`
  `fusionauth_error`); everything else they cannot explain stays `Internal`.
  Port errors reach the service as `GithubError`, so map them with
  `.map_err(Into::into)`, never `GithubError::Internal(e.into())`, which turns
  an outage back into a 500. A GitHub 403 is a refusal only after
  `throttling` rules out a rate limit.
- `GithubError::Forbidden`, `SetupUserNotLinked`, and `RepositoryUnavailable`
  all map to the same 403 deliberately — don't let a response distinguish
  "app not installed" from "installed somewhere you have no claim to".

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
