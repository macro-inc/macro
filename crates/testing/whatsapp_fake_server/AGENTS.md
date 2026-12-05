# whatsapp_fake_server

Test support for WhatsApp linked devices: a fake WhatsApp server the real
`crates/comms/whatsapp/whatsmeow` port connects to over a local websocket, plus fake phones
(the other people) with real Signal sessions from `whatsmeow_signal`. The
`FakeWhatsApp` API in `src/lib.rs` covers users, groups, communities,
pictures, dropped connections, delivery counters and waiters.

## Gotchas

- Never point it at real WhatsApp; it listens only on `127.0.0.1`.
- Only the root of trust is faked: the noise certificate chain is signed by a
  test root, so clients must use `test_signal()` (`TestSignal`). Prekey,
  pairing and message crypto are real.
- `FakePhone::scan_qr` approves a client's QR code; the client signs, gets the
  515 restart and logs in as device 1, 2, ….
- Routing is LID-first like WhatsApp today: groups use
  `addressing_mode="lid"`, usync returns LIDs, delivered stanzas carry
  `participant_pn` / `sender_pn` (`address_by_lid_only` drops it in a group).
- A delivered message stays unacked until the device sends a receipt or ack;
  if the connection drops it returns to the offline queue and is redelivered
  on the next login, then `<ib><offline/>`.
- Waiting is event driven (`Shared::wait_for` re-checks on every state
  change); never add sleep loops.
- Media is plain HTTP: clients set `ClientConfig::media_base_url` to
  `media_base_url()`; phones use whatsmeow's own media crypto.
- Unhandled IQs get an empty `result`; add a handler in `State::handle_iq`
  when the port starts parsing a response.
- whatsmeow drops a `w:gp2` notification whose change element lacks a
  required attribute (a `<subject>` needs `s_t`), with only an error log.
  `change_group` names the actor as `participant` / `participant_pn`;
  `rename_group` and `remove_from_group` name no one, as WhatsApp's own do.
- Phones answer their devices' history and placeholder-resend requests;
  `answer_history_requests(false)` makes an offline phone.
- A poll vote is encrypted with the poll's message secret for the voter's LID:
  take it from the poll's `message_context_info`.
- `hide_picture` answers 401 for everyone but the owner; `rate_limit_pictures`
  answers 429.
