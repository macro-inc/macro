# favorites

User- and team-scoped ordered favorites (sidebar, Home/Soup) for any entity
type. The GraphQL surface is `crates/graphql/graphql_favorite`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- A new favoritable kind goes in `validate_favoritable`
  (`core/src/mutation_service.rs`) and, if it can be deleted, in
  `list_favorites` (`outbound/src/pg_favorites_repo.rs`).
- Authorize adds with `ports::FavoriteView`, not `ViewAccessLevel`: channels
  resolve to channel roles, which `ViewAccessLevel` never accepts.
- The AI tool omits legacy chat targets and advertises only types the mutation
  service supports; `ExternalChat` is favoritable through the generic entity
  reference.
- `outbound/merge::retarget_favorites_in` points favorites of merged CRM
  records at the record that stays, one per user, in the caller's transaction.
