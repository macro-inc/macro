---
pr: 1228
title: "fix(github): keep Macro user ids out of GitHub, webhook and custom source spans"
date: 2026-12-12
area: "observability"
crates:
  - "github_core"
  - "github_outbound"
  - "github_pull_requests_core"
  - "webhook_outbound"
  - "source_custom"
paths:
  - "Cargo.lock"
  - "crates/integrations/github/core/Cargo.toml"
  - "crates/integrations/github/core/src/service/installation_tokens.rs"
  - "crates/integrations/github/core/src/service/link.rs"
  - "crates/integrations/github/core/src/service/link_test.rs"
  - "crates/integrations/github/core/src/service/pull_request_records.rs"
  - "crates/integrations/github/core/src/service/reachable_repositories.rs"
  - "crates/integrations/github/core/src/service/sync.rs"
  - "crates/integrations/github/outbound/src/github_auth_client.rs"
  - "crates/integrations/github/outbound/src/github_oauth_client.rs"
  - "crates/integrations/github/outbound/src/pg_github_repo.rs"
  - "crates/integrations/github/outbound/src/pg_installation_claims.rs"
  - "crates/integrations/github/outbound/src/pull_request_metadata.rs"
  - "crates/integrations/github_pull_requests/core/src/service.rs"
  - "crates/integrations/sources/source_custom/src/server_directory.rs"
  - "crates/integrations/webhook/outbound/src/pg_repository.rs"
  - "deny.toml"
  - "postmortems/2026/2026-12-12-pr1228-keep-macro-user-ids-out-of-github-webhook-and-custom-source-spans.md"
severity: user-facing
source: written
---

# fix(github): keep Macro user ids out of GitHub, webhook and custom source spans

[#1228](https://github.com/macro-inc/macro-internal/pull/1228), opened 2026-12-12.

## Symptom

GitHub link, installation token, reachable repository and installation setup
spans, the installation claim queries, the pull request facet span, the
webhook repository spans and the custom source directory span exported the
user's email address. Inserting or deleting a GitHub link recorded the whole
link (Macro id and GitHub username), the OAuth client logged the GitHub
account's verified email, and a refused installation logged the Macro id.

## Root cause

A `MacroUserIdStr` prints the email address by `Display` and `Debug`.
`#[tracing::instrument(skip(self))]` recorded the user argument, some spans
named it again in `fields(%macro_user_id)`, and `GithubLink` derives `Debug`.

## Fix

Skip the identity arguments, drop the `macro_user_id`, `email` and
`source_id` fields, and record a link by its id. GitHub repository owners are
named `repo_owner` so the span rules can tell them from people.

## How it was found

A security audit of spans against `.agents/rules/observability.md`.

## Prevention

`link_spans_do_not_carry_the_users_email` exports the link service's spans to
memory and fails if any attribute holds an address. The ast-grep rules from
[#1208](https://github.com/macro-inc/macro-internal/pull/1208) cover these
crates once their `ignores` entries are dropped.

## Prior art

- [#1213](https://github.com/macro-inc/macro-internal/pull/1213) `postmortems/2026/2026-12-12-pr1213-keep-payer-and-user-ids-out-of-billing-spans.md`: same leak in billing spans; same test pattern.
- [#1208](https://github.com/macro-inc/macro-internal/pull/1208) `postmortems/2026/2026-12-12-pr1208-keep-user-ids-out-of-agent-tool-and-code-mode-skill-spans.md`: adds the rules with a shrinking ignore list.
- [#11163](https://github.com/macro-inc/macro/pull/11163) `postmortems/2026/2026-11-18-pr11163-keep-user-email-addresses-out-of-spans-and-logs.md`: `MacroUserIdStr` prints the address, so `#[instrument]` must skip identity arguments.
