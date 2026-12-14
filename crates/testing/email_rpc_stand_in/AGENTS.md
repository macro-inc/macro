# email_rpc_stand_in

The email service's internal gRPC API on a local stack, for the suggestions
bench (`crates/ai/suggestions/suggestion_generation/bench`, which runs it from
`stub.ts`). `RecentMail` answers from the persona files the bench writes; every
other call, and a recent read for a person with no file, goes to the real
email service. Callers reach it through `OVERRIDE_EMAIL_SERVICE_RPC_URL`.

## How it works

- A newest read answers `inbox/{email}.json`; exactly the month read
  `window/{email}.json`; exactly the sent read `sent/{email}.json`. The two
  window reads come from `reads.json`, which the bench writes from
  `personas.ts`. A person with a month file gets any other window refused
  (`InvalidRequest`); a person without one is forwarded.
- It serves with the stack's `email-service` leaf, so callers trust it as the
  email service. It forwards as a caller each RPC's policy allows
  (`email_service_rpc::caller`): the harness's leaf for recent mail, mailbox
  reads and `mail`, the authentication service's for `Provision`/`Release`,
  the email service's for `DraftAhead`.
- Forwarded errors keep their code and message; an unreachable or timed-out
  service answers `Unavailable`.

## Checks

- `just rust-test -p email_rpc_stand_in`

## Gotchas

- Forwarding drops the original caller: through the stand-in, any caller may
  make any RPC. Never run it outside a local stack.
- Persona files are the serde JSON shape of `RecentInboxMessagesResponse`;
  a field the bench writes must deserialize into it.
