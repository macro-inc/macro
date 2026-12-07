# email_service_client

Typed HTTP client for `email_service`. `EmailServiceClient` makes internal
service-to-service calls; `EmailServiceClientExternal` (`src/external.rs`)
calls with the caller's JWT. Pick the type that matches the caller.


## Gotchas

- New endpoint calls inject the caller's trace context
  (`macro_tower_layers::inject_trace_headers`); most older modules predate
  that, so don't copy one as a template without adding it.
- Internal callers of the routes the email service's internal gRPC API
  serves (recent mail, agent mailboxes, `mail` admin, drafts ahead of time)
  use `email_service_rpc`, not this client.
