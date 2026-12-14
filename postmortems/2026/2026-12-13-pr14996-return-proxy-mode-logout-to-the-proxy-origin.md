---
pr: 14996
title: "fix(web): return proxy-mode logout to the proxy origin"
date: 2026-12-13
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/servers.test.ts"
  - "apps/web/src/lib/core/constant/servers.ts"
severity: user-facing
source: written
---

# fix(web): return proxy-mode logout to the proxy origin

[#14996](https://github.com/macro-inc/macro/pull/14996).

## Symptom

Signing out of an app served through the single-origin local proxy sent the browser to `http://localhost:3000`, an address nothing serves there. Any proxy host other than that port (a tunnel or alias hostname, a different port) ended on an error page.

## Root cause

`proxyServers()` in `servers.ts` reused the direct-port `auth-logout` value (`serverHostLocal`), which assumes the web app runs on port 3000. In proxy mode the app is served from the proxy origin, so the fixed address is wrong.

## Fix

In proxy mode `auth-logout` is the proxy origin itself. The proxy does not route the identity provider, and the sign-out request to auth-service already ends the provider's sessions, so returning to the app is the whole logout. Direct-port and hosted values are unchanged.

## How it was found

Signing out of a local stack opened through its proxy on a host other than `localhost:3000`.

## Prevention

`servers.test.ts` asserts that, with a proxy origin (configured or `same-origin`), `auth-logout` is on that origin, and that direct local ports keep their value.

## Prior art

- [#13203](https://github.com/macro-inc/macro/pull/13203): sign-out ends the provider's SSO sessions through auth-service, which is why no provider redirect is needed locally.
- [#2083](https://github.com/macro-inc/macro/pull/2083): made logout always navigate to `SERVER_HOSTS['auth-logout']`, which exposed the wrong proxy-mode value.
