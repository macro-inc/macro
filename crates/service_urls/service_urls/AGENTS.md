# service_urls

## What it is

Typed URLs for Macro services and third-party APIs, with defaults for local,
development, and production environments. Callers depend on `service_urls`
and resolve the URL they need with a constructor such as `AppServiceUrl::new()`.

## Start here

- `src/endpoints.rs` defines the endpoint types and the `ServiceUrls` collection.
- `src/lib.rs` defines the `service_url!` macro, the shared value type, and override handling.

## Recipes

- Add a URL using `service_url!` in `src/endpoints.rs`. Add a parse test in
  `src/test.rs` and update the other URL tables as applicable. The
  [configuration rule](../../../.agents/rules/config-and-service-urls.md)
  lists the runtime copies.

## Checks

- `cargo test -p service_urls` checks defaults, env overrides, and both forms of the macro.
