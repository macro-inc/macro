# connector_cli

Two binaries. Family guide: [`connector`](../AGENTS.md).

- `connector` (`src/bin/connector/`): the operator's CLI. `main.rs` only
  registers subcommand groups; each group is its own module file
  (`token.rs`: `keygen`, and `mint-token`, which refuses unless
  `ENVIRONMENT=local`; `client.rs` + `client/`: a mock Macro on the private
  API and the live check, [CLIENT.md](CLIENT.md)).
- `connector-migrate` (`src/main.rs`): re-seals Macro Connect's grants into
  the connector service's store. Run book, refusals and mapping:
  [README](README.md).

**On hold (2026-12-06):** whether Macro Connect's grants migrate at all is
undecided, so `connector-migrate` is frozen as it is: don't extend it, or anything that
only serves it (per-customer partition URLs), until that is decided.

## Gotchas

- Dry run by default (reads, decrypts, writes nothing); `--apply` writes.
  Freeze Connect (connects and its keep-alive sweep) before `--apply`.
- New `ConnectionId` = UUIDv5 of Connect's ID (`CONNECTION_ID_NAMESPACE`,
  never change it). A row already under it is skipped, never overwritten:
  the new service may have rotated its refresh token since.
- Refuse, don't guess: a row whose client the new service can't name, or
  whose app, user or envelope is unusable, is reported and not written.
- `AccountId` = Connect's `vendor_account` (else `connect:<old id>`); label
  = the definition's name until an identify replaces it.
- DCR clients go in through `ClientImport` (`PgClientRegistry::replace` /
  `add_replaced`): only Connect's current, shared-callback client may
  become current.
- Output and logs carry counts, app IDs and connection IDs only, never a
  user ID (an email) or a token.

## Checks

- `cargo test -p connector_cli` with a Postgres 14 as in
  [`outbound`](../outbound/AGENTS.md) (one end-to-end test on it).
- The FakeVendor refresh test runs a migrated grant through the real core.
