# user_events

Kafka event models for `macro.users`: changes to a user's own profile that
other people see, keyed by user id. Published by the authentication service;
fanned out by `crates/comms/contacts` and delivered by `crates/integrations/webhook`.

- `event_type` names are public webhook event names; renaming one breaks SDK
  and webhook consumers.
