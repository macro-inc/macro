---
pr: 14150
title: "fix(hosted_runtimes): a new image gets its own tries at a release"
date: 2026-12-05
area: "hosted_runtimes"
crates:
  - "hosted_runtimes"
paths:
  - "crates/hosted_runtimes/src/domain/release_rollout.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/runtime_updates.rs"
  - "crates/macro_db_client/migrations/20261205210000_hosted_runtime_image_changed_at.sql"
  - "postmortems/2026/2026-12-05-pr14150-a-new-image-gets-its-own-tries-at-a-release.md"
severity: internal
source: written
---

# fix(hosted_runtimes): a new image gets its own tries at a release

[#14150](https://github.com/macro-inc/macro/pull/14150).

## Symptom

After a dev image roll, three teammate computers stayed on the new image's
runtime and the channel never offered them its current release again.

## Root cause

The rollout skips a computer for a release after three guest refusals in a
row. All three refusals had come from the runtime of the computer's previous
image, before the roll; the new image boots its own runtime, but its refusal
count carried over, so the computer stayed skipped until the next release.

## Fix

`record_image` stamps when the image changes, and the rollout ignores attempts
that finished before it, toward a skip and toward the retry backoff.

## How it was found

The computers' last attempts all predated the image upgrade's replacement
times, and the release was the channel's target with no newer one.

## Prevention

Tests cover the domain rule and the stored timestamp. The guest daemon path
writes images only through `record_image`, so it keeps the rule.

## Prior art

`record_image` already cleared `runtime_version` on an image change for the
same reason: the new image runs its own runtime.
