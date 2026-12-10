---
pr: 780
title: "fix(crm): load company logos through the image proxy"
date: 2026-12-10
area: "crm"
crates:
  - "crm_outbound"
  - "crm_core"
  - "image_proxy_service"
  - "document_storage_service"
  - "agent_harness_service"
  - "agent_tools"
  - "xtask_local"
  - "apps/web"
paths:
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
  - "apps/web/src/lib/core/component/company-logo-src.test.ts"
  - "apps/web/src/lib/core/component/company-logo-src.ts"
  - "crates/ai/primitives/agent_tools/src/build_context.rs"
  - "crates/databases/crm/core/src/company_logo.rs"
  - "crates/databases/crm/outbound/src/company_logo_images.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "docs/agent-guide/crm.md"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/image_proxy_service/src/api.rs"
  - "services/image_proxy_service/src/api/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: written
---

# fix(crm): load company logos through the image proxy

[#780](https://github.com/macro-inc/macro-internal/pull/780).

## Symptom

Setting a company logo from a public image URL (SDK `setLogoFromUrl`, and so
MCP) failed with "could not fetch the public logo image", and automatic company
logos showed the building icon in lists, headers, breadcrumbs, mentions and
pickers.

## Root cause

Both paths fetched remote images through the unfurl service's unauthenticated
`/proxy` route on the public gateway: the server-side import built
`<UnfurlServiceUrl>/proxy` in `company_logo_images.rs`, and `EntityIcon` loaded
automatic logos with `proxyResource`. The gateway now answers that route with a
fixed 403, so every import and every uncached logo load failed.

## Fix

The import fetches through `image_proxy_service`'s authenticated `/proxy` with
the internal API key and the importing user, which the proxy requires of an
internal caller, and maps a refused credential to a server error instead of a
bad URL. The web picks the logo source in `companyLogoSrc` (custom logos from static
files, automatic ones through `proxyImageUrl`) and loads proxied logos with the
session cookie, or a native fetch in the apps, as markdown images do. Local
stacks reach the image proxy in-network, which now serves the peer address for
callers that send no `X-Forwarded-For`.

## How it was found

A customer report that logos could not be set through MCP, reproduced on dev,
then traced to the gateway's response for the unfurl proxy.

## Prevention

`company_logo_import_uses_the_image_proxy_and_copies_bytes_under_the_callers_ownership`
requires the internal key and the acting user on the proxy request, and
`company_logo_import_reports_a_refused_proxy_credential_as_a_server_fault`
covers a refused credential.
`proxy_serves_in_network_callers_without_a_forwarded_address` covers in-network
callers, and `company-logo-src.test.ts` fails if automatic logos load through
anything but the image proxy.

## Prior art

- [#8927](https://github.com/macro-inc/macro/pull/8927): remote images move to the authenticated proxy through `proxyImageUrl`.
- [#9309](https://github.com/macro-inc/macro/pull/9309): an anonymous cross-origin `<img>` to the proxy gets 401; send credentials.
- [#11474](https://github.com/macro-inc/macro/pull/11474): native apps fetch proxied images with the native session (`createNativeImageSrc`).
- [#9202](https://github.com/macro-inc/macro/pull/9202): Macro's own static files load directly, not through the proxy.
- [#11048](https://github.com/macro-inc/macro/pull/11048): the image proxy refuses scoped agent credentials; the import sends the internal key and the acting user, never a scoped token.
