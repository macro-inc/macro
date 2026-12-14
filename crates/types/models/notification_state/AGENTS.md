# notification_state

The shared `NotificationState` lifecycle enum (`Unseen` / `Seen` / `Done`), its
`ACTIVE` set and transition policy, with JSON, Postgres (`postgres` feature) and
GraphQL (`graphql` feature) mappings. When a notification transitions belongs
to `notification`. Read the module doc comment in `src/lib.rs` first.

## Checks

- `just rust-test -p notification_state --features postgres,graphql`

## Gotchas

- Viewing timestamps are historical metadata, not another state representation.
- `item_filters` and `graphql_soup_filter_input` compile this crate to wasm:
  keep it free of non-wasm-safe dependencies outside the optional features.
