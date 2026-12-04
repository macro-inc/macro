# github

## What it is

The GitHub integration behind agent sessions and document storage: account
linking, the GitHub App installation and webhook sync, and the OAuth link
flow, in the hexagonal layout.

## Start here

- `README.md`, `app-webhooks.json`: the App's reviewed webhook subscriptions,
  minimum permissions and manual registration steps (the JSON is a manifest
  fragment, not live configuration).
- `src/inbound/github_sync_router.rs`: install redirect, OAuth callback and
  the webhook handler.
- `src/domain/service/pull_request_records.rs`: storing a PR's record per
  source of its installation and pushing it to their members.
- `src/broker.rs`: every verified delivery, published to
  `macro.github_webhooks` for subscribers such as routines.
- `src/outbound/github_sync_client.rs`, `github_auth_client.rs`: GitHub's
  REST and App API clients.

## Scope

- Owns: account linking (`link`), App installation and webhook sync (`sync`),
  installation claims (`installation_claims`), and their routes.
- Not here: the PR model, merge rules and PR service →
  `crates/github_pull_requests`, which `src/domain/models.rs` re-exports.

## Boundaries

- Depends on: `github_pull_requests`, `foreign_entity`, `documents`,
  `fusionauth`, `connection_gateway_client`, `macro_service_urls`,
  `notification`.
- Used by: agent_harness_service, `agent_harness`, `agent_egress`,
  document_storage_service, authentication_service, `scheduled_action`.

## Recipes

- Add a routine webhook event: review `app-webhooks.json` and `README.md`,
  then apply registration manually after approval; ingestion already publishes
  every verified event.
- Add a GitHub API call: an outbound client → the domain service that needs it.

## Checks

- `cargo test -p github --all-features` with local PostgreSQL and Redis
  (`REDIS_URL` overrides the Redis endpoint).
- `just check` in this directory (`cargo check --all-features`).

## Gotchas

- Verify webhook signatures in constant time (`hmac`/`subtle`), never `==`.
- `GithubError::Forbidden`, `SetupUserNotLinked` and `RepositoryUnavailable`
  all answer the same 403: never reveal "not installed" versus "installed
  where you have no claim".
- Outages are `GithubError::Upstream` (502/503). Map port errors with
  `.map_err(Into::into)`, never `GithubError::Internal(e.into())`; a GitHub
  403 is a refusal only after `throttling` rules out a rate limit.
- Diff tokens need both `pull_requests:read` and `contents:read`.
- OAuth grant writes hold the user guard, then the GitHub account guard,
  through grant and DB changes; disconnect uses the same order. Keep lock and
  advisory waits bounded at five seconds.
- Grant replacement is unlink and relink; preserve Macro links so a later
  verified OAuth attempt can recreate a lost grant. Missing identities or
  grants require reauthentication; infrastructure errors stay errors.
- Accepted link tokens are reused for 60 s per process
  (`TOKEN_VALIDATION_WINDOW`); rejected ones are never remembered.
- A personal installation counts only while its installer is the linked
  account.
- A coding session's PR link stores records a minute later so the webhook's
  "opened" notification, which fires only on the first record, still sends.
- Merge-option changes never disable an existing auto-merge request before
  enabling another method; native stack writes need explicit scope.
- `closedBy` comes only from the closing webhook's sender; clear closing
  details only on a confirmed reopen.
- Keep webhook, PR sync and gateway publish spans in one trace, with the PR
  record id and outcome.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
- `crates/github_pull_requests/AGENTS.md`
