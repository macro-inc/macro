# channel_labels

Role model for `pattern-http`; keep it exemplary, change the skill when you change the shape.

Shared or private named groups of chat channels in the Chat sidebar. Read the
`src/lib.rs` module doc for the sharing and visibility rules first. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p channel_labels_core -p channel_labels_inbound -p channel_labels_outbound --features postgres` (`SQLX_OFFLINE` unset).
- `SQLX_OFFLINE=true cargo check -p channel_labels_core -p channel_labels_inbound -p channel_labels_outbound --all-features`.

## Gotchas

- `outbound/src/section_membership.rs` (feature `notification_sections`) must
  keep its scope and rule matching aligned with `pg_channel_labels_repo.rs`.
- Omitted scope selects team for members and personal otherwise; explicit
  personal labels accept visible team, public, and private channels, never DMs.
- Every team member sees the same team labels in the same order; only
  per-member channel visibility inside a label differs.
- Team labels stay restricted to the team's channels; personal labels require
  active channel membership.
- `/channel-sections` reuses label storage through `for_sections`
  constructors; a section uses explicit picks or a name rule, and applying a
  rule atomically replaces the picks.
- Sections expose unjoined team channels only within the verified team scope.
  Legacy labels and previews stay participant-only; legacy smart-tag writes
  stay read-only.
- PATCH `{label_id}` takes optional `targetScope: "personal" | "team"`;
  omission keeps rename behavior. A transfer keeps the section's ID and
  contents but rejects any member the actor cannot access or the destination
  cannot label, including unjoined rule matches moving to personal scope.
  Conflicting manual destination assignments move atomically.
