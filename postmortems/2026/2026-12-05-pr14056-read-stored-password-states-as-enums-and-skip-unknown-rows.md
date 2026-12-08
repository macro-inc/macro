---
pr: 14056
title: "fix(passwords): read stored states as enums, and let one unknown row skip, not fail, a listing"
date: 2026-12-05
area: "passwords"
crates:
  - "passwords"
paths:
  - "crates/passwords/src/outbound/postgres/agent.rs"
  - "crates/passwords/src/outbound/postgres/credential_request.rs"
  - "crates/passwords/src/domain/agent.rs"
  - "crates/passwords/src/domain/agent/ports.rs"
  - "crates/passwords/src/domain/agent/credential_request.rs"
  - "crates/passwords/src/domain/models.rs"
  - "postmortems/2026/2026-12-05-pr14056-read-stored-password-states-as-enums-and-skip-unknown-rows.md"
severity: internal
source: written
---

# fix(passwords): read stored states as enums, and let one unknown row skip, not fail, a listing

[#14056](https://github.com/macro-inc/macro/pull/14056).

## Symptom

None seen in production yet. A row whose state the running release can't name (a newer release's state during a rolling deploy) made a whole listing fail as `Unavailable`: an item's agent access, an agent's items, the review queue and the access-event outbox.

## Root cause

The state columns (access request status and permission, access event status, TOTP enrollment state, credential request need, status and event kind) are TEXT, and each adapter mapped them with its own `match` arms. Listings decoded every row with `?` inside one `collect`, so one bad row ended the listing.

## Fix

The domain enums derive strum's `EnumString` and `IntoStaticStr` (snake_case), so the stored text has one definition. Reads go through `state_of`, which warns naming the column and the text. Listings keep the rows that decode and warn about the rest; an undecodable access event is deferred, as credential request events already were. Stored text is byte-identical, and a test lists every variant's text against the columns' CHECKs.

## How it was found

The teammates audit's "strings where types belong" list.

## Prevention

A new test drops the CHECK, stores an unknown state for one agent, and checks that the other agent's row still lists and that the unknown event backs off. It fails on the old adapter with `Unavailable`. New state columns should derive the enum's text and decode listings row by row.

## Prior art

- [#13474](https://github.com/macro-inc/macro/pull/13474) made credential request events back off when undecodable instead of holding the batch; this applies the same rule to access events and listings.
- [#11146](https://github.com/macro-inc/macro/pull/11146): a hand-written DB decoder disagreed with serde on unknown kinds; decode stored text in one place. A skipped row here grants nothing: it reads as no access.
- [#8221](https://github.com/macro-inc/macro/pull/8221): an unknown variant newer than the enum crashed an exhaustive match on the web; parse at the boundary and degrade per item.
