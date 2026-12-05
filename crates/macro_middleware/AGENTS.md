# macro_middleware

Axum middleware shared by several services, each piece behind its own Cargo feature
(`cloud_storage`, `tracking`). A catch-all crate that must shrink, not grow (CS-23):
middleware specific to one domain or service belongs in that crate.

## Gotchas

- `connection_drop_prevention_handler` wraps only POST/PUT/PATCH/DELETE in a spawned
  task, so a dropped client connection doesn't cancel an in-flight mutation; GET and
  HEAD pass through by design. The task `capture`s the request's `agent_correlation`
  attribution so its events stay stamped, and runs in the request's span so the
  handler's spans stay in its trace.
