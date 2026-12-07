---
name: pattern-typed-urls
description: "How URLs are typed here today — macro_service_urls for Macro's own services and third-party hosts, url::Url parsed at the boundary for everything else. Load before adding a field, parameter, config value or API type that holds a URL, URI, href, endpoint or origin."
---

# Typed URLs pattern

A URL is parsed once, where the string enters (an HTTP body, config, a database
row, user input), and travels as a parsed type. Macro's own services and
third-party hosts with a local double are never configured as strings at all:
they are typed per environment in `service_urls`.

## Role model

`crates/platform/config/service_urls`: the `service_url!` table gives each service a
newtype with `local`/`dev`/`prod` defaults and an `OVERRIDE_<NAME>` escape
hatch, read once at startup. Copy it for any new service or third-party host.

Target: `macro_url` / `macro_path` crates and `@macro-inc/url` / `@macro-inc/path`; not built yet.

Don't copy: config structs with `pub foo_url: String`, or URLs built with
`format!("{base}/{path}")`.

## How we do it

- Another Macro service's URL, or a public origin: `XServiceUrl::new()`, never
  an env var or a match on `Environment` ([pattern-config](../pattern-config/SKILL.md)).
- Any other URL: parse to `url::Url` in the inbound adapter or config loader;
  domain code takes `Url`, not `&str`/`String`.
- Join with `Url::join` on a base that ends in `/`.
- Web: hosts from `SERVER_HOSTS`, app origin from `getWebOrigin`; a native
  `URL` object over a `string`.

## Rules

- [Config and service URLs rule](../../rules/config-and-service-urls.md),
  CS-14–18 and the Service URLs section (the four hand-copied URL tables).

## Gotchas

- `Url::join` replaces the last segment unless the base ends in `/`:
  `https://x/v1` + `items` is `https://x/items`.
- `Url`'s `Debug` prints passwords; don't log database URLs.
- A new or changed service URL updates every copy of the table: Rust,
  `infra/packages/shared/src/service_urls.ts`, `apps/web/.../servers.ts`,
  `packages/sdk/src/config.ts`, worker `[env.*.vars]`.

## Test

`cargo test -p service_urls` (override resolution). For a new use, test
the parse boundary: the invalid string is rejected there.
