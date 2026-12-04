---
pr: 7438
title: "fix(github): safely initialize verified pull request index rows"
date: 2026-10-03
area: "github"
crates:
  - "github"
  - "github_pull_requests"
paths:
  - ".sqlx/query-07bd38eeebbfbe491683e8847603e5db8ea18a4a31bf629cb5815468978966df.json"
  - ".sqlx/query-4f15555a7c13bf38d91db2d521d803d96a252c73055a096b35ea2ff2bde0523d.json"
  - ".sqlx/query-7def3a5b4182036221075516893c9d6870a82fbdffe6a9bc93fe37c6fc6ca8e3.json"
  - ".sqlx/query-94f5a5246d7c12c3b472a767e8f81a2783496b17d443bc64a0a900b2a0cf1606.json"
  - ".sqlx/query-a74cb158102fb166fe5c32127188fac0f39c57cacf43c677e513996f06be6f85.json"
  - ".sqlx/query-aa9592f76b10e53415c3d06dcdc76d1277d5c0d8522b6b0a64b5b71951da2edc.json"
  - ".sqlx/query-b697cca28b0208c99dafa96fbcd5ff017a234dd7b8dc7c479db4b226b34f826d.json"
  - ".sqlx/query-c96b43f28b4c42a7805ce09dcbee2838d33e401e24c9d608cbe6489620da14dd.json"
  - ".sqlx/query-ce05940abd256a8c92e81ada0b2a4935e9353b7ed741fc398e4d36043df86d8e.json"
  - ".sqlx/query-e015cc7677f63b6dc09eb419879a0bec4ad127cebb49758e076b4e489da45e22.json"
  - "crates/github/src/domain/models/repository.rs"
  - "crates/github/src/domain/service/pull_request_index.rs"
  - "crates/github/src/domain/service/pull_request_index/test.rs"
  - "crates/github_pull_requests/src/domain/models.rs"
  - "crates/github_pull_requests/src/domain/models/index.rs"
  - "crates/github_pull_requests/src/domain/ports.rs"
  - "crates/github_pull_requests/src/domain/service.rs"
  - "crates/github_pull_requests/src/domain/service/index.rs"
  - "crates/github_pull_requests/src/domain/service/test.rs"
  - "crates/github_pull_requests/src/domain/service/test/index.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo/index.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo/index/test.rs"
severity: user-facing
source: enriched
---

# fix(github): safely initialize verified pull request index rows

[#7438](https://github.com/macro-inc/macro/pull/7438), merged 2026-10-03.

## Symptom

The pull-request index backfill could overwrite existing rows, omit sparse source metadata, or leave partial failures unclear to callers.

## Root cause

`pull_request_index.rs` reconstructed rows by repository name and rewrote them each time. It did not expose detailed per-page failures.

## Fix

The backfill uses identity-verified source records, rejects conflicting keys, and initializes only missing rows atomically. `PullRequestIndexPage` reports failed installation IDs and separate failure counters for retries.

## How it was found

_not recorded_

## Prevention

`crates/github/src/domain/service/pull_request_index/test.rs` checks page summaries. The `github_pull_requests` domain and PostgreSQL index tests cover identity validation and initializing rows safely.

## Prior art

None found.
