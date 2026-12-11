---
pr: 837
title: "fix(crm): stop clearing the cache each time a denied member's access is rechecked"
date: 2026-12-11
area: "crm"
crates:
  - "cache_core"
  - "soup_filter_cache_adapter"
paths:
  - "crates/local_cache/cache_core/src/engine/authority.rs"
  - "crates/local_cache/cache_core/src/engine/authority/test.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/permissions/test.rs"
severity: user-facing
source: written
---

# fix(crm): stop clearing the cache each time a denied member's access is rechecked

[#837](https://github.com/macro-inc/macro-internal/pull/837).

## Symptom

On dev, a team member whose CRM access was turned off lost the on-device cache every time the app checked their access again (reconnect, focus, a response hint). Loads in flight restarted each time. A file opening on a phone ended at "Unable to load this document", and on desktop it loaded the file's body again and again. Main's email end-to-end `authority-files.spec.ts` failed on phone, and desktop loaded the body 5 times instead of 2.

## Root cause

#636 added the visibility revision to `transition_authority_with_revision` in `cache_core`. It moved the "this proof repeats the settled authority, change nothing" return behind `!clear`. The CRM adapter sets `clear` for every `:denied` proof, so a repeat of the same denial took the clearing path. That path wipes storage, issues a new generation and retires the session. The retirement reconnected, the reconnect checked access again, and the loop continued. The web worker's `repeatsSettledAuthority` still assumed a repeat writes nothing.

## Fix

The engine returns "unchanged" for a ready authority with the same policy and visibility revision before it looks at `clear`, as it did before #636. Every clear #636 added still happens, because each of them changes the policy or the revision or finds an unready marker.

## How it was found

Main's email end-to-end browser suite started failing on the file-loading test after #636. Bisecting its range and reading the phone trace showed repeated member-access proofs and reconnects. Comparing the engine with its pre-#636 version found the reordered check.

## Prevention

An engine test pins the contract: a transition to the settled authority with `clear = true` changes nothing (no new generation, no revision, storage kept). An adapter test pins it for a denial proven again. Both fail without the fix. The end-to-end file-loading spec covers the user-visible path.

## Prior art

- [#14001](https://github.com/macro-inc/macro/pull/14001) (`2026-12-04-pr14001-preserve-views-through-cache-transport-recovery.md`): a replacement cache owner's unchanged authority read as a team change and remounted views. Retire only when the proof differs.
- [#12581](https://github.com/macro-inc/macro/pull/12581): made a denial clear the cache like an account change. That makes it essential that a repeat of the denial never reaches the clear.
- [#11971](https://github.com/macro-inc/macro/pull/11971) and [#746](https://github.com/macro-inc/macro-internal/pull/746): coordinator restarts and reconnect loops. A cleanup that triggers its own trigger needs a fixed point.
