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
source: backfilled
---

# fix(contacts): keep emails out of spans and close the worker span each round

[#11712](https://github.com/macro-inc/macro/pull/11712), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Two tracing problems in the contacts service ([task](https://macro.com/app/task/01a1fb2c-2e3f-7b5b-99b9-fc646ac81ef4)):

1. **User emails in spans and logs.** Macro user ids are emails. The domain
   service's `process_message` was `#[tracing::instrument]`ed without skipping
   its argument, so whole contacts messages were recorded by `Debug`, and they
   showed up in Datadog. An audit of the crate found more: `query_contacts` and
   the gateway notifier recorded the user id, the HTTP handlers recorded the
   acting user and the add-contact body, the picture fan-out recorded the user,
   and gateway errors carried the request URL, which names the user.
2. **A span that never closed.** The SQS worker instrumented its never-ending
   `poll` loop, so one span stayed open for the life of the process and none
   of its rounds formed a finished trace.

## Fix

```
request ──► SqsContactsQueue::publish ──► SQS message
                 adds `traceparent`           │
                 message attribute            ▼
                                  ContactsWorker::poll (no span)
                                        │ one per message
                                        ▼
                     contacts.worker.process_message (root, parented on traceparent)
                       └─ parse_message ─ contacts.process_message ─ contacts.invalidate …
```

Every producer (document storage, authentication, email, AI tools, agent
harness) publishes through `SqsContactsQueue`, so the attribute covers them
all. A message without it, from a producer still on older code, starts its own
trace; older workers ignore the attribute.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
