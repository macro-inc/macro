---
pr: 679
title: "fix(unfurl): require a caller on every unfurl route"
date: 2026-12-10
area: "unfurl"
crates:
  - "unfurl_service"
  - "agent_harness_service"
  - "web"
  - "infra"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.tsx"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/lib/core/component/Link.tsx"
  - "apps/web/src/lib/core/component/ProxiedImage.tsx"
  - "apps/web/src/lib/core/util/imageProxy.test.ts"
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/service-clients/service-unfurl/client.ts"
  - "docs/design/artifacts-platform.md"
  - "infra/stacks/unfurl-service/Pulumi.dev.yaml"
  - "infra/stacks/unfurl-service/Pulumi.prod.yaml"
  - "infra/stacks/unfurl-service/index.ts"
  - "infra/stacks/unfurl-service/unfurl-service.ts"
  - "postmortems/2026/2026-12-10-pr679-require-a-caller-on-every-unfurl-route.md"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/unfurl_service/AGENTS.md"
  - "services/unfurl_service/Cargo.toml"
  - "services/unfurl_service/src/api.rs"
  - "services/unfurl_service/src/api/context.rs"
  - "services/unfurl_service/src/api/proxy.rs"
  - "services/unfurl_service/src/api/test.rs"
  - "services/unfurl_service/src/api/unfurl.rs"
  - "services/unfurl_service/src/config.rs"
  - "services/unfurl_service/src/main.rs"
severity: user-facing
source: written
---

# fix(unfurl): require a caller on every unfurl route

[#679](https://github.com/macro-inc/macro-internal/pull/679).

## Symptom

`GET /unfurl/proxy`, `GET /unfurl`, and `POST /unfurl/bulk` answered anyone,
signed in or not: each fetched whatever public URL it was given, from our own
outbound address, and returned the bytes (`/proxy`) or the page's metadata.

## Root cause

`unfurl_service` had no authorization at all: its router took no
`MacroAuthorizationExtractor`, and its context had no token validator. The
SSRF-safe client refuses private and metadata addresses, but a public URL was
fetched for any caller. Any host that trusts our outbound address therefore
trusted every anonymous request routed through these endpoints. The browser
loaded link favicons through `/proxy` with no credentials, which kept the route
anonymous.

## Fix

- `/unfurl` and `/unfurl/bulk` take `UserOrInternal`: a signed-in user or one
  of our services acting for one. `/proxy` takes `InternalOnly`. Both run as
  `route_layer`, so unknown paths still 404 and `/proxy`'s `sandbox_headers`
  still cover 401 and 403. User API keys and bot tokens are refused: the
  service has no database to check them.
- `/unfurl` and `/unfurl/bulk` also refuse a credential that signs an agent
  scope (`refuse_signed_scopes`), as the image proxy does, since a URL carries
  whatever its caller puts in it. Code mode's host table records unfurl so.
- No service calls `/proxy` now that the CRM logo import goes through the
  image proxy (#780), so `InternalOnly` changes no caller.
- The web app loads link favicons through the authenticated image proxy
  (`ProxiedImage`, with the native apps' session fetch), as company logos
  already do, and `proxyResource` is gone.
- The unfurl stack can read the JWT and Macro API token keys from Secrets
  Manager, as the image proxy's stack does.

## How it was found

A security review of the routes that fetch caller-named URLs.

## Prevention

`services/unfurl_service/src/api/test.rs` sends each route anonymous, user,
internal, internal-without-user, wrong-key, user API key, bot token, and scoped
and unscoped agent requests on both mounts and checks the status, so a route
that drops a layer fails. The service's `AGENTS.md` says every new route
takes one of the two layers.

## Prior art

- [#5708](https://github.com/macro-inc/macro/pull/5708), [#10412](https://github.com/macro-inc/macro/pull/10412): SSRF hardening of the unfurl fetches (address checks after redirects); they limited where the service fetches, not who may ask.
- [#3959](https://github.com/macro-inc/macro/pull/3959), [#1858](https://github.com/macro-inc/macro/pull/1858): the image proxy's SSRF hardening; that service already authenticated every caller, which this change moves the browser onto.
- [#11132](https://github.com/macro-inc/macro/pull/11132): gave `/proxy` responses the image proxy's headers; kept on 401 and 403 here.
- [#11048](https://github.com/macro-inc/macro/pull/11048): the image proxy refuses scoped agent credentials; `/unfurl` now does the same, where before it took no credential at all.
- [#14718](https://github.com/macro-inc/macro/pull/14718), [#276](https://github.com/macro-inc/macro-internal/pull/276): the CRM logo import that called `/proxy`, and its feature-gated test; [#780](https://github.com/macro-inc/macro-internal/pull/780) moved it and company logos onto the image proxy.
