---
pr: 11743
title: "fix(cache-core): keep the account witness when deleting records"
date: 2026-11-23
area: "cache-core"
crates:
  - "cache-core"
  - "client"
paths:
  - "crates/client/cache-core/src/engine.rs"
severity: user-facing
source: backfilled
---

# fix(cache-core): keep the account witness when deleting records

[#11743](https://github.com/macro-inc/macro/pull/11743), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

`Engine::delete_keys` and `delete_keys_with_projection_changes` delete whatever keys they are given, including the engine's own account witness, `__meta:identity`. Deleting the witness leaves the account's records in storage. What happens on the next account's write then depends on the engine instance:

- An engine that read the witness before the delete still holds it in memory, sees a different account and wipes the cache.
- An engine opened after the delete finds no witness, binds the new account and keeps the previous account's records.

No app path deletes the witness today. The app's deletion effects name entity keys, and permission retirement keeps identity metadata. But nothing in the engine stopped it.

## Fix

- Both delete methods skip keys with the `__meta:` prefix, which no entity key can carry (typenames cannot contain `:`). A delete that names no metadata borrows the key slice as before.
- Only a reset or `clear` removes the witness and the authority marker. `delete_keys_with_projections` goes through `delete_keys_with_projection_changes`, so it is covered as well.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
