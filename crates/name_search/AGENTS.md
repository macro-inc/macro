# name_search

## What it is

Part of the Search feature: Postgres name search over channels and chats, plus
match highlighting. Used by `search_service`'s name-match path (unified
`/search` in `name` and `name_content` mode, `/search/channel/name`) and by AI
tools.

## Start here

- `src/channel.rs` + `src/channel/test.rs`: `search_channel_names`. This crate
  splits the query into terms, builds the match and excluded patterns, pages,
  resolves and highlights; the SQL match is
  `channels::outbound::channel_name::match_channel_names`.
- `src/chat.rs` + `src/chat/test.rs`: `search_chat_names` and its SQL.
- `src/highlight.rs`: `highlight_name` marks up matched substrings.
- `fixtures/`: SQL seed fixtures for channels, members, chats and chat tags.

## Scope

- Owns: name-search patterns, cursors and highlighting for channels and chats;
  the chat name SQL.
- Not here: the channel naming rule and its SQL →
  `crates/channels/src/outbound/channel_name.rs`; content and full-text search →
  `models_search`, `search_service`; OpenSearch entity types →
  `models_opensearch`.

## Boundaries

- Depends on: `channels` (outbound feature), `models_opensearch`,
  `models_search_cursor`.
- Used by: `search_service`.

## Checks

- `cargo test -p name_search` (`SQLX_OFFLINE` unset; needs a local MacroDB).

## Gotchas

- Channel name search is viewer-aware: a DM is found by the other participant,
  an unnamed private channel by any other member, a persona DM by its bot, and a
  term holding `@` matches another active member's address, never the viewer's
  own.
- Chat exclusions are literal substrings; a chat must meet every `tag_groups`
  group by any one of its option ids.

## Related

- Rules: `.agents/rules/rust/db.md`
- Docs: `crates/channels/AGENTS.md`
