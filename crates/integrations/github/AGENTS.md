# github

Account linking, the GitHub App installation and webhook sync, and the OAuth
link flow. The PR model and merge rules live in `crates/integrations/github_pull_requests`.
`README.md` and `app-webhooks.json` hold the App's reviewed subscriptions,
minimum permissions and manual registration steps (a manifest fragment, not
live config); every verified delivery is published to `macro.github_webhooks`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p github_core -p github_inbound -p github_outbound --all-features` with local PostgreSQL and Redis
  (`REDIS_URL` overrides the endpoint).

## Gotchas

- Verify webhook signatures in constant time (`hmac`/`subtle`), never `==`.
- `Forbidden`, `SetupUserNotLinked` and `RepositoryUnavailable` all answer the
  same 403: never reveal "not installed" versus "installed, no claim".
- Outages are `GithubError::Upstream` (502/503). Map port errors with
  `.map_err(Into::into)`; a GitHub 403 is a refusal only after `throttling`
  rules out a rate limit. Diff tokens need `pull_requests:read` and
  `contents:read`.
- OAuth grant writes hold the user guard, then the GitHub account guard,
  through grant and DB changes; disconnect uses the same order. Bound lock and
  advisory waits at 5 s.
- Grant replacement is unlink and relink; keep Macro links so a later verified
  OAuth attempt can recreate a lost grant. Missing identities or grants need
  reauthentication; infrastructure errors stay errors.
- Accepted link tokens are reused for 60 s per process; rejected ones never.
- A personal installation counts only while its installer is the linked
  account.
- A coding session's PR link stores records a minute later so the webhook's
  "opened" notification, sent only on the first record, still fires.
- `outbound/code_review_stack.rs` reads complete native stacks with the sync
  operation's installation token. `domain/service/pull_request_stack.rs`
  reconciles old and new members under a repository guard, keeps snapshots on
  failed reads and validates the 1,000-item bound. Stack sync needs a positive
  verified repository ID; resolve case-insensitive reads to stored key
  spellings before exact-key writes, departed members included.
- Native stack writes need explicit scope, use asynchronous direct merge or
  queue submission, keep pending UUIDs, and tell queue admission from merged.
  Automatic enable/disable forwards `includeStack` through the viewer token.
- Merge-option changes never disable an existing auto-merge before enabling
  another method.
- `closedBy` comes only from the closing webhook's sender; clear closing
  details only on a confirmed reopen.
- Fetch review threads inline after ordinary PR sync for actual PR webhook events only. Reserve a five-second database fetch slot before GraphQL; skip classified failures without retries and preserve ordinary reviews. Trace numeric identities and counts without logging content.
- Use `outbound/graphql.rs` for all GitHub GraphQL calls and bounded pagination; preserve OAuth partial results without logging provider content.
