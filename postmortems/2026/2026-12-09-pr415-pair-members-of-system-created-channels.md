---
pr: 415
title: "fix(contacts): pair members of system-created channels like any other channel"
date: 2026-12-09
area: "contacts"
crates:
  - "contacts_core"
  - "contacts_outbound"
  - "contacts_service"
  - "channels_core"
paths:
  - ".sqlx/query-9d2dd46a67c695aacf1703853d38c317cf408b71d6c8ede0ed017ac08b120106.json"
  - ".sqlx/query-f4b360c12c6c526dc1a45175ccc47a66504d5b9098c125bf5a7d033d17031dae.json"
  - "checks/checks/python/macro_email_domain.py"
  - "crates/comms/channels/core/src/side_effects.rs"
  - "crates/comms/channels/core/src/side_effects/test/interactions.rs"
  - "crates/comms/contacts/core/src/backfill.rs"
  - "crates/comms/contacts/core/src/backfill/audit.rs"
  - "crates/comms/contacts/core/src/backfill/audit/test.rs"
  - "crates/comms/contacts/core/src/backfill/channels.rs"
  - "crates/comms/contacts/core/src/backfill/channels/test.rs"
  - "crates/comms/contacts/core/src/backfill/test.rs"
  - "crates/comms/contacts/core/src/models/backfill.rs"
  - "crates/comms/contacts/outbound/src/repository/backfill.rs"
  - "crates/comms/contacts/outbound/src/repository/backfill/channel_page.sql"
  - "crates/comms/contacts/outbound/src/repository/backfill/fixtures/directory.sql"
  - "crates/comms/contacts/outbound/src/repository/backfill/test.rs"
  - "services/contacts_service/Cargo.toml"
  - "services/contacts_service/README.md"
  - "services/contacts_service/src/bin/contacts_backfill.rs"
severity: internal
source: written
---

# fix(contacts): pair members of system-created channels like any other channel

[#415](https://github.com/macro-inc/macro-internal/pull/415).

## Symptom

`contacts_backfill audit` failed in under a second against the dev database
with `ColumnDecode { index: "2", source: UnexpectedNullError }` on
`contacts.backfill.channel_page`. Every audit and every channel or
direct-message backfill pass starts with that read, so none could run.

## Root cause

The backfill told apart the private channel created for each new user at
signup by its name prefix plus a hard-coded list of member addresses.
`channel_page.sql` computed that name match as a boolean and forced it
non-null with the sqlx `!` override, but `comms_channels.name` is nullable,
so an unnamed private channel decoded as NULL. The name match was fragile
besides: the owner can rename the channel, an earlier version used a
different name pattern, and the address list drifts from the one signup uses.

## Fix

Drop the special case. These channels now pair their members like any other
private channel, in the backfill and in the live writer (which skipped
channels created by the system bot; only the signup channel is created that
way). `channel_page.sql` reads no name, the roster setting and the
`--support-roster` flag are gone, and the audit loses its class for them.

## How it was found

The approved read-only audit of the dev database, run before the dev backfill.

## Prevention

`an_unnamed_private_channel_pairs_its_members` loads an unnamed private
channel through the audit, and failed with the old query.
`a_channel_macro_creates_for_a_user_pairs_its_members` and
`a_private_channel_pairs_its_members_whoever_created_it` pin that live and
backfill pair these channels alike.

## Prior art

None found.
