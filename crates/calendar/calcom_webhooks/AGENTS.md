# calcom_webhooks

Receives cal.com booking webhooks and fires analytics events. Macro's own
calendar and booking domain lives in `crates/calendar/calendar_events` and
`crates/calendar/calendar_scheduling`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- Signature verification is HMAC-SHA256 over the raw body; never re-serialize
  the payload before verifying.
