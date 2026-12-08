---
pr: 8225
title: "fix(auth): answer third-party outages with 502/503 instead of 500"
date: 2026-11-01
area: "auth"
crates:
  - "authentication_service"
  - "fusionauth"
  - "github"
  - "sdk"
  - "sdk-docs"
  - "upstream_error"
  - "web"
paths:
  - ".agents/rules/rust/code.md"
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "apps/web/src/lib/queries/auth/github-link.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/upstreamErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/upstreamErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/fusionauth/AGENTS.md"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/apple.rs"
  - "crates/fusionauth/src/error.rs"
  - "crates/fusionauth/src/error/test.rs"
  - "crates/fusionauth/src/google/oauth.rs"
  - "crates/fusionauth/src/google/oauth/test.rs"
  - "crates/fusionauth/src/identity_provider/link.rs"
  - "crates/fusionauth/src/identity_provider/login.rs"
  - "crates/fusionauth/src/identity_provider/lookup.rs"
  - "crates/fusionauth/src/identity_provider/search.rs"
  - "crates/fusionauth/src/identity_provider/test.rs"
  - "crates/fusionauth/src/identity_provider/unlink.rs"
  - "crates/fusionauth/src/jwt/refresh.rs"
  - "crates/fusionauth/src/jwt/revoke.rs"
  - "crates/fusionauth/src/jwt/test.rs"
  - "crates/fusionauth/src/logout.rs"
  - "crates/fusionauth/src/oauth.rs"
  - "crates/fusionauth/src/password.rs"
  - "crates/fusionauth/src/passwordless.rs"
  - "crates/fusionauth/src/user/create.rs"
  - "crates/fusionauth/src/user/delete.rs"
  - "crates/fusionauth/src/user/get.rs"
  - "crates/fusionauth/src/user/register.rs"
  - "crates/fusionauth/src/user/verify.rs"
  - "crates/github/AGENTS.md"
  - "crates/github/Cargo.toml"
  - "crates/github/src/domain/models.rs"
  - "crates/github/src/domain/ports/link.rs"
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/domain/service/link_test.rs"
  - "crates/github/src/domain/service/link_test/lookup.rs"
  - "crates/github/src/inbound.rs"
  - "crates/github/src/outbound/github_auth_client.rs"
  - "crates/github/src/outbound/github_oauth_client.rs"
  - "crates/github/src/outbound/github_oauth_client/test.rs"
  - "crates/upstream_error/AGENTS.md"
  - "crates/upstream_error/CLAUDE.md"
  - "crates/upstream_error/Cargo.toml"
  - "crates/upstream_error/src/lib.rs"
  - "crates/upstream_error/src/response.rs"
  - "crates/upstream_error/src/test.rs"
  - "packages/sdk-docs/reference/generated/auth/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/CheckGithubLinkStatusErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/DeleteGithubLinkErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/EnrichGithubPullRequestsErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetGithubPullRequestMergeabilityErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/InitGithubLinkErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/MergeGithubPullRequestErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/SetGithubPullRequestDraftErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/SetGithubPullRequestStateErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/UpstreamErrorCode.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/UpstreamErrorResponse.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "rules/ast-grep/rust-fusionauth-classify-transport.yml"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/github_pull_requests.rs"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
  - "services/authentication_service/src/api/link/github.rs"
  - "services/authentication_service/src/api/link/github/test.rs"
  - "services/authentication_service/src/api/oauth2/github.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): answer third-party outages with 502/503 instead of 500

[#8225](https://github.com/macro-inc/macro/pull/8225), merged 2026-11-01.

## Symptom

Provider outages reached auth and GitHub endpoints as HTTP 500, obscuring the distinction from application faults.

## Root cause

Outbound provider failures were folded into generic internal errors as they crossed adapter and route boundaries.

## Fix

Classify transport and provider failures using `UpstreamFailure` and carry `UpstreamError` through the domain error paths. Map the result to HTTP 502 or 503 before falling back to generic server errors.

## How it was found

Production route telemetry recorded repeated 500 responses associated with provider failures.

## Prevention

Add classification tests in `crates/upstream_error/src/test.rs` and response coverage in the auth service's GitHub link and internal Google token tests.

## Prior art

None found.
