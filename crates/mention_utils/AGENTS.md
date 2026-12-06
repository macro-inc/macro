# mention_utils

The `@mention` chip wire format (`<m-user>`, `<m-channel>`, `<m-bot>`, GitHub
PR links, ...) embedded in message and document text: `nom` parsers, the chip
serializer, and `PlainTextFormatter` for notification bodies, digests and
search. Who gets notified is `model_notifications`/`messages`.

## Gotchas

- Write new chip parsers with `nom`, not hand-rolled string scanning, and
  round-trip them in `src/tests.rs`.
- Agents leave `documentName` empty or omit it (the app shows the live name),
  so `PlainTextFormatter` writes a nameless document mention as its kind in
  angle brackets (`<task>`, `<message>`). Escape that text wherever it lands in
  HTML.
- `without_leading_reply_targets` drops the `<m-reply-target>` quotes a reply
  opens with and keeps the rest as written, for text stored as markup (a
  channel invite's message).
