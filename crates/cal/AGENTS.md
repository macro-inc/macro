# cal

Receives cal.com booking webhooks and fires analytics events. Macro's own
calendar and booking domain lives in `crates/calendar_events` and
`crates/calendar_scheduling`.

- Signature verification is HMAC-SHA256 over the raw body; never re-serialize
  the payload before verifying.
