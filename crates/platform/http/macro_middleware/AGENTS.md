# macro_middleware

Axum middleware shared by several services, each piece behind its own Cargo feature
(`cloud_storage`, `tracking`). A catch-all crate that must shrink, not grow (CS-23):
middleware specific to one domain or service belongs in that crate.

## Gotchas

- `connection_drop_prevention_handler` wraps only POST/PUT/PATCH/DELETE in a spawned
  task, so a dropped client connection doesn't cancel an in-flight mutation; GET and
  HEAD pass through by design. The task keeps the request's span and `capture`s its
  `agent_correlation` attribution so its events stay stamped. A handler panic unwinds
  as it would inline (CS-57: no `JoinError` recovery), dropping the connection, so a
  handler behind it must not panic.
