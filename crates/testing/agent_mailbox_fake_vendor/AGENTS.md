# agent_mailbox_fake_vendor

An in-memory fake of the deadsimple.email REST routes the `agent_mailbox` adapter uses,
for local stacks and previews without a provider key. `xtask_local` runs it as a sidecar
when the stack has no real `DEADSIMPLE_API_KEY`. No real mail moves; every response
carries `x-fake-vendor: not-live`.

## How it works

Mail between two fake mailboxes is delivered in memory; mail to any other address lands
in `/fake/outbox`. `POST /fake/deliver` (API key) simulates mail from outside; it alone
accepts optional `headers` (name → value), `injection_risk` (`none`|`low`|`medium`|`high`)
and `html_body`, so tests can send automated, risky or designed mail. Reads and listings
show `headers` and `injection_risk` (`{}` and `none` for mail between fake mailboxes);
`html_body` and `text_body` appear only on a read. One API key serves every route, and
each mailbox's `max_sends_per_hour` guardrail answers `429`.

Webhooks mimic the provider: `POST/GET /v1/webhooks`, `DELETE /v1/webhooks/{id}`; an
API-registered webhook gets a random 64-hex secret. Every message a fake mailbox receives
posts `message.received` to each webhook whose `inbox_ids` is empty or names that
mailbox, signed with `X-DSE-Webhook-Timestamp` and `X-DSE-Webhook-Signature: sha256=<hex>`
(HMAC-SHA256 of `"<timestamp>.<body>"`), in the background, best effort, three attempts.
`--webhook-url`/`FAKE_VENDOR_WEBHOOK_URL` with `--webhook-secret`/
`FAKE_VENDOR_WEBHOOK_SECRET` (both or neither) registers one account-wide webhook at
startup with that secret, so the receiving service verifies it with its own config.

## Checks

- `just rust-test -p agent_mailbox_fake_vendor`: the real adapter against the fake.

## Gotchas

- Keep its shapes in step with `agent_mailbox/src/outbound/deadsimple.rs`; the tests run
  that adapter against it.
