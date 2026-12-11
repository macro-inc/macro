# source_custom

`CustomSource` (`sources.id` `custom`, provider Custom): MCP servers a user
added by URL, signed in to with Macro's own OAuth client
(`integrations_outbound::mcp_servers::server_rows`). It has no catalog
(`apps()` is empty, and the seed gives it no rows) and registers as the
process's `ServerDirectory`.

## Gotchas

- `source_native` reads the same table: a row at a built-in address
  (`integrations_outbound::overlays::Overlays::is_built_in`, which covers
  GitHub's) is native's and never listed, changed or redeemed here. Adding a
  server at a built-in address stores the row and answers that app.
- Sign-ins finish on the OAuth redirect (`finish(Finish::Redirect)`): peek the
  flow (`OAuthClient::pending_sign_in`) and answer `None` without redeeming
  for a built-in server's flow or an account the caller can't finish.
- Only `integration_catalog` depends on this crate; never depend on
  `source_native`.
