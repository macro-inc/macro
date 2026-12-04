# macro_user_id

The `MacroUserId` newtype (`macro|<email>`) and its `nom` parser, generic over string
storage (`cowlike::CowLike`). It is the most widely used identity type in the backend:
a change to parsing or to `Debug`/`PartialEq` semantics is widely felt.

## Gotchas

- A `MacroUserId` is an email: never record one in a span field or log.
- `MacroUserId::eq` compares only the underlying string, not the derived email offsets;
  a new field needs a look at `PartialEq` and `Debug`.
- The `sqlx` and `schema` features add `sqlx::Type` and `utoipa::ToSchema`; most callers
  need only the default.
