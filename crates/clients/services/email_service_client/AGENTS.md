# email_service_client

Typed HTTP client for `email_service`. `EmailServiceClient` makes internal
service-to-service calls; `EmailServiceClientExternal` (`src/external.rs`)
calls with the caller's JWT. Pick the type that matches the caller.

## Gotchas

- New endpoint calls inject the caller's trace context
  (`macro_tower_layers::inject_trace_headers`, as
  `get_recent_inbox_messages` does); most older modules predate that, so
  don't copy one as a template without adding it.
