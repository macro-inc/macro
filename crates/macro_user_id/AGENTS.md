# macro_user_id

The `MacroUserId` newtype (`macro|<email>`), its `nom` parser (generic over
`cowlike::CowLike`), and `AGENT_EMAIL_DOMAIN` for agent teammate accounts. Widely
used across the backend: parsing or `Debug`/`PartialEq` changes are broadly felt.

## Gotchas

- A `MacroUserId` is an email: never record one in a span field or log.
- `MacroUserId::eq` compares only the underlying string, not the derived email offsets;
  a new field needs a look at `PartialEq` and `Debug`.
- The `sqlx` and `schema` features add `sqlx::Type` and `utoipa::ToSchema`; most callers
  need only the default.
