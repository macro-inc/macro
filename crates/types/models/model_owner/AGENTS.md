# model_owner

Typed owner references for Macro entities (`Owner`/`OwnerType`: a user, bot or
team principal) and `CreationPrincipal`, kept separate from the acting user.
Whether an owner has access lives in `models_permissions` and `entity_access`.

- `src/team.rs`'s `OwnerTeamFacts` (who an owner's team link grants access to)
  must stay in lockstep with PostgreSQL's set-based `owner_team`: a behavior
  change needs matching adapter tests on both sides.
- Check: `just rust-test -p model_owner --features sqlx` to exercise the Postgres
  type impl.
