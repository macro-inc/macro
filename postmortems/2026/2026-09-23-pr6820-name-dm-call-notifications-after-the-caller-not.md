---
pr: 6820
title: "fix(call): name DM call notifications after the caller, not the callee"
date: 2026-09-23
area: "call"
crates:
  - "call"
  - "channels"
paths:
  - "crates/call/src/domain/ports.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/outbound/pg_call_repo.rs"
  - "crates/call/src/outbound/pg_call_repo/test.rs"
  - "crates/channels/src/outbound/channel_name.rs"
severity: user-facing
source: backfilled
---

# fix(call): name DM call notifications after the caller, not the callee

[#6820](https://github.com/macro-inc/macro/pull/6820), merged 2026-09-23.

## Symptom

When someone starts a call in a DM, the mobile incoming-call notification shows the **callee's own name** instead of the caller's. E.g. Jacob calls Teo → Teo's phone says "Incoming Call in #Teo Nys" (and the CallKit sheet's `channel_name` is "Teo Nys").

Root cause: `CallService::get_or_create_call` resolved the channel name once, from the **caller's** perspective (`resolve_channel_name(channel_id, caller)`). DM channels are named after the *other* participant, so the caller's view of the DM is the callee's name, and that string was pushed to every recipient (VoIP payload `channel_name`, APNS title, and the persisted `call_started` metadata shown in the notification feed).

## Root cause

_not recorded_

## Fix

- `channels::outbound::channel_name::resolve_channel_name_for_viewers` — resolves one channel's name from the perspective of each of N viewers in a single pass (shares the existing queries with `batch_resolve_channel_names`; no new SQL text, so the `.sqlx` cache is unchanged).
- New `CallRepository::resolve_channel_name_for_viewers` port + `PgCallRepo` impl.
- `CallService` now resolves the name per recipient and groups both the VoIP payload batches and the APNS `SendNotificationRequest`s by the name each recipient sees (`group_recipients_by_channel_name`). Named channels still collapse into a single request; DMs and unnamed private (group DM) channels get per-viewer names.

Hexagonal boundary checked: the per-recipient naming policy lives in the domain service; the repo port only returns viewer→name facts; no authz changes.

## How it was found

_not recorded_

## Prevention

- `cargo test -p call` — 228 passed (live local DB), including new:
  - `resolve_channel_name_for_viewers_names_a_dm_after_the_other_participant` — DB test asserting the callee resolves to `"Jacob Beckerman"` while the caller's own view (the old behaviour) is `"Teo Nys"`.
  - `resolve_channel_name_for_viewers_uses_the_stored_name_for_every_viewer`, `..._is_empty_for_unknown_channel_or_no_viewers`.
  - `group_recipients_by_channel_name_*` (DM, named channel, unnamed group DM, unresolved).
- `cargo test -p channels` — passed.
- `SQLX_OFFLINE=true cargo clippy -p call -p channels -D warnings` — clean (confirms SQLx cache still covers all lib queries).
- `just check` — OK.

Not verified on a physical iOS device (no device in this environment); the DB test reproduces the exact name inversion.

## Prior art

_not recorded_
