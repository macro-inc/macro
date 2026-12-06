---
name: pattern-external-provider
description: How Macro calls a third-party HTTP API here — a domain port, one outbound adapter per vendor with its own reqwest client, a typed base URL, a redacted key, classified failures, named spans, and a fake or wiremock test. Load before adding or changing a client for an outside service (a SaaS API, a vendor REST endpoint, a fetch of a user-supplied URL), or when a provider call times out, leaks a secret, or answers 500.
---

# External provider pattern

A call to a service Macro doesn't run goes through a domain port in the
domain's terms (`MailProvider`, `SearchProvider`, `UnfurlFetcher`). One adapter
in `outbound/src/<vendor>.rs` implements it and owns the wire shapes, the
`reqwest::Client`, the base URL and the key. It turns every answer into a
domain value or a typed provider error. Tests run the real adapter against
`wiremock` or a fake vendor, never the provider.

Not here:
- User OAuth connections and tokens: [pattern-connected-accounts](../pattern-connected-accounts/SKILL.md).
- Paid upstreams called on someone's behalf: [pattern-metered-gateway](../pattern-metered-gateway/SKILL.md). Their adapters follow this skill too.
- Calls to another Macro service: [pattern-rpc](../pattern-rpc/SKILL.md).
- Webhooks a provider sends us: [pattern-webhooks](../pattern-webhooks/SKILL.md).

## Role model

`crates/ai/teammates/agent_mailbox`'s `outbound/src/deadsimple.rs`, with its wiremock tests
and `crates/testing/agent_mailbox_fake_vendor`. It is the one vendor adapter with the
whole shape:
- a port with a closed `ProviderError`;
- a typed `DeadSimpleApiUrl` and a redacted `ApiKey`;
- one client with a timeout, and a `request()` helper that adds auth and trace headers;
- encoded path ids and idempotency keys;
- one `failure()` classifier;
- named `skip_all` spans;
- a fake vendor whose tests run the real adapter.

Don't copy:
- Its own 503/502 mapping. New adapters use `upstream_error::UpstreamError`,
  as `crates/clients/vendors/fusionauth` does.
- `crates/integrations/github` outbound: the base URL is hardcoded in four files with a
  `#[cfg(test)]` override, every failure is a 500, and the test is a raw TCP mock.
- `crates/projects/tasks/task_dedup/outbound/src/cohere.rs`: `Client::new()` with no timeout,
  a hardcoded URL, and `anyhow` errors.

## How we do it

- **Port.** Domain types and a closed error enum: `Unavailable`, `KeyRefused`,
  `NotFound`, `Rejected`, plus the outcomes the service must tell apart. No
  `reqwest`, `http` or vendor names in it.
- **Naming.** Name the adapter for the vendor (`DeadSimple`). Use
  `Reqwest<Port>` only when the target is any URL a user gives us.
- **Base URL.** Use a `service_url!` type with the provider's host in every
  environment. Doubles are reached with `OVERRIDE_<NAME>`, never with a
  `#[cfg(test)]` field or a `with_base_url`
  ([pattern-typed-urls](../pattern-typed-urls/SKILL.md), [pattern-config](../pattern-config/SKILL.md)).
- **Key.** Read it once through config, into a newtype with a redacted
  `Debug`. Send it in a header, never in the path or query.
- **Client.** Build one in the constructor and return the build error. Use a
  named timeout const, plus a connect timeout for arbitrary hosts. Send every
  request through one helper that adds auth, version headers and
  `inject_trace_headers`.
- **Failures.** First handle the 4xx statuses the endpoint documents. Send the
  rest through `UpstreamFailure::from_status`, and transport errors through
  `from_transport`. Call `without_url()` on errors whose URL carries tokens.
- **Retries.** Retry only `Unavailable`/`RateLimited`, on idempotent or keyed
  calls, a bounded number of times, honouring `Retry-After`. Long syncs share
  one pacer per connection (`import_notion`'s `RequestPacer`). Waits of minutes
  belong in a job ([pattern-background-jobs](../pattern-background-jobs/SKILL.md)).
- **Untrusted URLs.** Turn redirects off (or check each hop), use a
  private-address-refusing resolver and `no_proxy()`, and cap the body size.
  Copy `crates/integrations/unfurl/outbound/src/{reqwest_fetcher,resolver,http_safety}.rs`.
- **Spans.** Give each port method
  `#[tracing::instrument(name = "<crate>.<vendor>.<op>", skip_all, err)]`, and
  record ids as fields ([pattern-observability](../pattern-observability/SKILL.md)).

## Rules

- CS-19, CS-20, CS-22 (`rust/code.md`); CS-62 (`rust/libraries.md`); CS-72 (`rust/security.md`).
- `.agents/rules/config-and-service-urls.md`.
- `rules/ast-grep/rust-fusionauth-classify-transport.yml`: the guard shape for a provider crate.
- Target: `provider_http` and `public_egress` crates, with ast-grep guards. Not built yet.

## Gotchas

- reqwest has no default timeout, so a call through `Client::new()` can hang a handler.
- Without `skip_all`, `#[tracing::instrument]` records keys and bodies as span fields.
- A 401/402/403 on Macro's key is a deployment fault (500 plus an alert). On a
  user's grant it is connection state.
- A 409 or a timeout on a keyed write may have succeeded. Retry under the same key.
- GitHub's rate limit is a 403 with `x-ratelimit-remaining: 0`, which
  `from_status` can't see. Read the provider's documentation.

## Test

- Adapter: `wiremock` in `outbound/src/<vendor>/test.rs`. Assert the path,
  auth, idempotency key and body, with one test per status class.
- Domain: a hand-written fake of the port ([pattern-testing](../pattern-testing/SKILL.md)).
- Local stack and end-to-end: an emulator or fake vendor (`gmail_emulator`,
  `outlook_emulator`, `model_emulator`, `capsolver_emulator`,
  `agent_mailbox_fake_vendor`, `whatsapp_fake_server`) through `OVERRIDE_<NAME>`.
- No test reaches the real provider.
