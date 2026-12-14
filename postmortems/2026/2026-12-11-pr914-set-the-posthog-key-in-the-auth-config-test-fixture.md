---
pr: 914
title: "fix(auth): set the PostHog key in the config test fixture"
date: 2026-12-11
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/config/test.rs"
severity: internal
source: written
---

# fix(auth): set the PostHog key in the config test fixture

[#914](https://github.com/macro-inc/macro-internal/pull/914).

## Symptom

`cargo test -p authentication_service` on `main` failed nine `config::test`
tests with `missing field POSTHOG_API_KEY` when deserializing `Config`.

## Root cause

#457 moved `PosthogApiKey` from `maybe_env_vars!` to `env_vars!`, making
`Config::posthog_api_key` required, but did not add `POSTHOG_API_KEY` to the
`config_values()` fixture in `src/config/test.rs`, which every config test
builds on.

## Fix

The fixture sets `POSTHOG_API_KEY`. It was the only required field missing:
with it, every `config::test` test passes.

## How it was found

Running the service's tests locally on `main`.

## Prevention

The repaired tests fail again on the next required field a change forgets
to add to the fixture. No new check: #457 merged without running them because
PR CI skips workspace Rust tests (they run on `main`), and that trade-off is
out of scope here.

## Prior art

None found (searched postmortems, git history and merged fix PRs for the
auth config fixture, `config_values`, `missing field`, `POSTHOG_API_KEY`).
