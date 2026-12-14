# invite_email

Metadata types and Askama templates for invitation emails (referral, team,
channel and call invites, colleague-joined). Sending lives in
`crates/notifications/notification`. Check: `just rust-test -p invite_email`; preview markup with
`preview_invite.py` (Jinja2, dummy data) instead of sending.

## Gotchas

- An unsubscribe link puts
  `notification_core::models::signing::unsubscribe_placeholder(TYPE_NAME)` in
  the `href`; the notification service signs it per recipient, and the type
  must be in its blockable list.
- Metadata is queued as JSON and published in the notification service's
  OpenAPI spec: a new field needs `#[serde(default)]` so queued payloads still
  deserialize, and `bun run gen-api notification-service` in `apps/web`.
- DM message emails put a stable message ID in the rate-limit key, so retries
  are suppressed without dropping later messages; channel invites keep the
  sender/channel limit.
- A channel invite's `message_content` is message markup shown through
  `message_text` (lenient parse, `PlainTextFormatter`): tags print as their
  words, reply quotes are dropped, and after an unparsable tag the rest stays
  escaped as written.
- The team invite promises what joining gives (`InviteePlan`), derived the way
  `join_team` grants: Pro only from an enterprise or subscribed team. Never let
  the copy promise more.
- Team invites are sent on the inviter's behalf (`from_name`, `reply_to`, a
  plain-text part mirroring the HTML). `inviter_name` is untrusted and optional:
  copy falls back to the address, and `from_name` stays unset without a name,
  since an address as display name looks like spoofing.
- `reminder` only prefixes "Reminder:" and shares the invite's rate-limit
  bucket (one per invite per hour), so reminders stay over an hour apart.
  Manual resends wait the same window (`invite_resend_interval`), mirrored by
  the web app's `teamInviteResend.ts`.
