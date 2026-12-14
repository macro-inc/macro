---
pr: 1460
title: "fix(block-pr): serve linked repository images of private pull requests"
date: 2026-12-14
area: "block-pr"
crates:
  - "github_pull_requests_core"
  - "github_pull_requests_inbound"
  - "github_outbound"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/features/block-pr/queries/pr-image-source.test.ts"
  - "apps/web/src/features/block-pr/queries/pr-image-source.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/getGithubPullRequestImageParams.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/integrations/github/AGENTS.md"
  - "crates/integrations/github/outbound/AGENTS.md"
  - "crates/integrations/github/outbound/src/pull_request_images.rs"
  - "crates/integrations/github/outbound/src/pull_request_images/test.rs"
  - "crates/integrations/github_pull_requests/core/src/models.rs"
  - "crates/integrations/github_pull_requests/core/src/models/images.rs"
  - "crates/integrations/github_pull_requests/core/src/models/images/test.rs"
  - "crates/integrations/github_pull_requests/core/src/ports.rs"
  - "crates/integrations/github_pull_requests/core/src/service/images.rs"
  - "crates/integrations/github_pull_requests/core/src/service/images/test.rs"
  - "crates/integrations/github_pull_requests/inbound/AGENTS.md"
  - "crates/integrations/github_pull_requests/inbound/src/images_router.rs"
  - "docs/agent-guide/pull-requests.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-14-pr1460-serve-linked-repository-images-of-private-pull-requests.md"
severity: user-facing
source: written
---

# fix(block-pr): serve linked repository images of private pull requests

[#1460](https://github.com/macro-inc/macro-internal/pull/1460).

## Symptom

On a private repository's pull request page, screenshots the description
linked as committed files (`github.com/{owner}/{repo}/raw/{sha}/…`) never
rendered: the image proxy request for each answered 404.

## Root cause

The page sent only uploaded attachment URLs to the pull request image route,
which reads with the viewer's GitHub App access. Every other GitHub image,
committed files included, went to the image proxy, which fetches anonymously;
`raw.githubusercontent.com` answers 404 for a private repository's file
without a token.

## Fix

The image route also serves a file of the pull request's own repository when
one of its stored bodies links to it, read from the contents API with a
repository-scoped `contents:read` token minted only for a user with a claim to
the App installation. The page routes `blob`/`raw` and
`raw.githubusercontent.com` links there; anything the route refuses (another
repository, SVG) falls back to the proxy as before.

## How it was found

A user report of a pull request whose four screenshots all failed to load;
reproduced by comparing an anonymous and an authenticated fetch of one file.

## Prevention

Service tests cover a linked file being read, a file no body links to, a file
of another repository and an unsupported type being refused unread. Adapter
tests cover the contents API read, a missing file, the size cap and a user
without an installation claim. The web test pins which URLs use the route.

## Prior art

- Commit 7afb4798ce5 added the pull request image route for private attachments only.
- Commit 2d0985d8c49 moved GitHub description images onto the anonymous image proxy.
