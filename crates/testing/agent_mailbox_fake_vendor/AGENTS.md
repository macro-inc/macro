# agent_mailbox_fake_vendor

## What it is

Part of agent mailboxes: an in-memory fake of the deadsimple.email REST routes
the `agent_mailbox` adapter uses, for local stacks and previews without a
provider key. No real mail moves; every response carries `x-fake-vendor: not-live`.

## How it works

Mail between two fake mailboxes is delivered in memory; mail to any other
address lands in `/fake/outbox`. `POST /fake/deliver` (API key) simulates mail
from outside; it alone accepts optional `headers` (name → value),
`injection_risk` (`none`|`low`|`medium`|`high`) and `html_body`, so tests can
send automated, risky or designed mail. A read carries `html_body`; a listing,
like its `text_body`, does not. Messages show both on read and list; mail between fake
mailboxes has `{}` and `none`. It accepts one API key for every route and
enforces each mailbox's `max_sends_per_hour` guardrail with a `429`.

Webhooks mimic the provider: `POST/GET /v1/webhooks`, `DELETE
/v1/webhooks/{id}`; an API-registered webhook gets a random 64-hex secret.
Every message a fake mailbox receives posts `message.received` to each
webhook whose `inbox_ids` is empty or names that mailbox, signed with
`X-DSE-Webhook-Timestamp` and `X-DSE-Webhook-Signature: sha256=<hex>`
(HMAC-SHA256 of `"<timestamp>.<body>"`). Delivery runs in the background,
best effort, three attempts. `--webhook-url`/`FAKE_VENDOR_WEBHOOK_URL` with
`--webhook-secret`/`FAKE_VENDOR_WEBHOOK_SECRET` (both or neither) registers
one account-wide webhook at startup with that secret, so the receiving
service verifies it with the secret from its own config.

## Scope

- Used by: `xtask_local` (`agent_mailbox_fake_vendor.rs`), which runs it as a
  sidecar when the stack has no real `DEADSIMPLE_API_KEY`.

## Checks

- `cargo test -p agent_mailbox_fake_vendor`: the real adapter against the fake.

## Gotchas

- Keep its shapes in step with `agent_mailbox/outbound/src/deadsimple.rs`; the
  tests run that adapter against it.
