---
pr: 7302
title: "fix(local): relabel FusionAuth kickstart mount for SELinux"
date: 2026-10-01
area: "local"
crates: []
paths:
  - "docs/RUNNING_LOCALLY.md"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: internal
source: backfilled
---

# fix(local): relabel FusionAuth kickstart mount for SELinux

[#7302](https://github.com/macro-inc/macro/pull/7302), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix local FusionAuth bootstrap on SELinux-enforcing hosts. The generated kickstart bind mount was read-only but lacked a container label, so FusionAuth could report healthy while skipping an unreadable `kickstart.json`. The local launcher then waited for an application that was never configured.

- Add `:ro,Z` to the per-instance, FusionAuth-only kickstart directory mount; retain read-only access and existing volume override semantics.
- Add regression coverage for default and named instances.
- Document non-destructive recovery without disabling SELinux, broad relabeling, or deleting auth data.

This is a standalone commit on `main`, extracted from the Slack-import work. No Slack-import implementation or schema changes are included. Hexagonal boundaries are unchanged: this only affects local Compose generation, not application authorization or business policy.

## How it was found

_not recorded_

## Prevention

- `env -u SQLX_OFFLINE cargo test -p xtask_local` — 119 passed.
- `cargo fmt -p xtask_local --check` — passed.
- `cargo clippy -p xtask_local --all-targets -- -D warnings` — passed.
- Scoped ast-grep checks on both changed Rust files — passed.
- Fedora/SELinux runtime reproduction: the existing mount produced `Permission denied`; after recreating only FusionAuth with `:ro,Z`, the kickstart was readable and the configured application API returned HTTP 200, preserving the database.

`just check` was attempted, but its Git-based change detection is ineffective in the jj-only workspace; the relevant checks above were run directly with the native toolchain.

## Prior art

_not recorded_
