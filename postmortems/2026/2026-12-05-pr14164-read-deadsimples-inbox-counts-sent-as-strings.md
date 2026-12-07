---
pr: 14164
title: "fix(agent_mailbox): read deadsimple's inbox counts sent as strings"
date: 2026-12-05
area: "agent_mailbox"
crates:
  - "agent_mailbox"
paths:
  - "crates/agent_mailbox/Cargo.toml"
  - "crates/agent_mailbox/src/outbound/deadsimple.rs"
  - "crates/agent_mailbox/src/outbound/deadsimple/test.rs"
  - "Cargo.lock"
severity: internal
source: written
---

# fix(agent_mailbox): read deadsimple's inbox counts sent as strings

[#14164](https://github.com/macro-inc/macro/pull/14164), merged 2026-12-05.

## Symptom

`teammates_admin --env dev mail list` exited 8 with "the mail provider failed". email_service's `agent_mailbox.admin.list` span read "provider unavailable".

## Root cause

deadsimple.email began returning `message_count` in `GET /v1/inboxes` as a numeric string. `ListedInbox.message_count` was `Option<u64>`, so the whole page failed to decode. `data()` turns any decode failure into `ProviderError::Unavailable`, and its warning didn't say which field broke.

## Fix

`message_count` now reads a number or a numeric string; anything else reads as unknown, since the count is display-only. Provider bodies decode through `serde_path_to_error`, and the warning names the JSON path and error category without the value.

## How it was found

The operator guide's examples were being run against dev. The `agent_mailbox.deadsimple.list_inboxes` span carried the event "response did not decode" for `/v1/inboxes?limit=100`. A read-only request with dev's key showed the field's new type.

## Prevention

A test decodes the provider's current listing shape, with counts sent both as strings and as numbers. The decode warning now names the path, so the next shape change is found from its span instead of by reading the provider's JSON.

## Prior art

- #11437: Graph sent `isRead: null` against a `bool`, and the whole decode failed. Make wire fields tolerant at the edge.
- #11571: a Gmail filter missing a field failed the whole list. That fix added `serde_path_to_error` errors that name the path, the style reused here.
- #13865: decode wrongly typed values through one typed codec instead of guessing. The lenient read here is limited to a display-only count.
