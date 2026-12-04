# name_search

Postgres name search and match highlighting over channels and chats, for
`search_service`'s name-match path and AI tools. The channel naming rule and
its SQL match live in `crates/comms/channels/outbound/src/channel_name.rs`; the chat
SQL lives here. Tests need a local MacroDB.

## Gotchas

- Channel name search is viewer-aware: a DM is found by the other participant,
  an unnamed private channel by any other member, a persona DM by its bot, and
  a term holding `@` matches another active member's address, never the
  viewer's own.
- Chat exclusions are literal substrings; a chat must meet every `tag_groups`
  group by any one of its option ids.
