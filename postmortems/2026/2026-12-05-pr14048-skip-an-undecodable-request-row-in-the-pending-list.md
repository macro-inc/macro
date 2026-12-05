---
pr: 14048
title: "fix(access-requests): skip an undecodable request row in the pending list"
date: 2026-12-05
area: "access-requests"
crates:
  - "access_requests"
paths:
  - "Cargo.lock"
  - "crates/access_requests/Cargo.toml"
  - "crates/access_requests/src/domain/models.rs"
  - "crates/access_requests/src/outbound/postgres.rs"
severity: user-facing
source: written
---

# fix(access-requests): skip an undecodable request row in the pending list

[#14048](https://github.com/macro-inc/macro/pull/14048), merged 2026-12-05.

## Symptom

No incident. One pending access request whose row did not decode would have
failed the reviewers' whole pending page, hiding every other request on that
item.

## Root cause

`PgRequestTransaction::pending` decoded its page with
`collect::<Result<_, _>>()`, so the first row with an unknown status or a
malformed requester id turned the page into an error. The status itself was
read and written through two hand-written string matches.

## Fix

`RequestStatus` derives `strum` `EnumString`/`AsRefStr` with the stored
spellings. Rows decode into a typed `StoredRequestError`; single-row reads
return it, and the pending page skips a bad row with a `warn!` naming the
table, request id and error.

## How it was found

Code reading during an audit of string-typed database state.

## Prevention

`decode_rows_skips_a_row_with_an_unknown_status` and
`stored_status_spellings_are_unchanged` in `outbound/postgres.rs`.

## Prior art

- [#3426](https://github.com/macro-inc/macro/pull/3426): skip rows with unknown file types in a backfill instead of failing the batch; same per-row skip.
- [#9726](https://github.com/macro-inc/macro/pull/9726): skip and retire malformed connection rows on read; one bad row must not fail the list.
