---
pr: 11712
title: "fix(contacts): keep emails out of spans and close the worker span each round"
date: 2026-11-21
area: "contacts"
crates:
  - "contacts"
paths:
  - "Cargo.lock"
  - "crates/contacts/AGENTS.md"
  - "crates/contacts/Cargo.toml"
  - "crates/contacts/src/domain/models/messages.rs"
  - "crates/contacts/src/domain/service.rs"
  - "crates/contacts/src/domain/service/picture_fanout.rs"
  - "crates/contacts/src/inbound/http.rs"
  - "crates/contacts/src/inbound/user_picture_consumer.rs"
  - "crates/contacts/src/inbound/worker.rs"
  - "crates/contacts/src/inbound/worker/test.rs"
  - "crates/contacts/src/lib.rs"
  - "crates/contacts/src/outbound/gateway.rs"
  - "crates/contacts/src/outbound/gateway/test.rs"
  - "crates/contacts/src/outbound/ingress.rs"
  - "crates/contacts/src/outbound/ingress/test.rs"
  - "crates/contacts/src/trace_context.rs"
  - "crates/contacts/src/trace_context/capture.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(contacts): keep emails out of spans and close the worker span each round

[#11712](https://github.com/macro-inc/macro/pull/11712), merged 2026-11-21.

## Symptom

Contacts tracing could expose user emails, and the worker did not emit a finished span for each poll round.

## Root cause

`process_message` traced a full debug argument and other paths recorded user IDs or URLs. The worker instrumented its never-ending poll loop.

## Fix

The contacts service skips sensitive tracing inputs and sanitizes gateway and ingress error reporting. `worker.rs` traces individual rounds so spans close.

## How it was found

The PR body records seeing contact arguments in traces and finding other sensitive fields during a code audit.

## Prevention

`contacts/src/inbound/worker/test.rs`, `outbound/gateway/test.rs`, and `outbound/ingress/test.rs` cover the revised tracing behavior.

## Prior art

None found.
