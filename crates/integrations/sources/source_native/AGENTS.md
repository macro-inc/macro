# source_native

`NativeSource` (`sources.id` `native`, provider Macro): Macro's own
integrations as one source. Two kinds of connection:

- The GitHub account link, dialing GitHub's MCP server with the link's token.
- The built-in vendor MCP servers (`mcp_overlays`: Linear, Notion's MCP, ...):
  the user's `mcp_servers` row at an overlay address, signed in to with
  Macro's own OAuth client (dynamic registration) through
  `integrations_outbound::mcp_servers::server_rows`.

Its catalog (`apps()`) is GitHub plus every overlay app, MCP only, named from
`integrations_outbound::app_metadata`.

## Gotchas

- `source_custom` reads the same table: rows are split by
  `integrations_outbound::overlays::Overlays::is_built_in` (an overlay
  address in any spelling, or GitHub's). A row at a built-in address is
  listed here as that address's apps and never by `source_custom`.
- The link's token lives with the link in the authentication service and is
  never stored here; GitHub's `mcp_servers` row holds only the toggle and
  name.
- The link page links whoever is signed in, so connecting GitHub refuses
  `ConnectingFor::ManagedAccount` (`SourceRefusal::SignedInAccountOnly`); a
  vendor server sign-in may be for a managed account.
- Sign-ins finish on the OAuth redirect: peek the flow
  (`OAuthClient::pending_sign_in`) and answer `None` without redeeming unless
  its server is built in (not GitHub's) and the flow's user is in
  `may_finish`.
- Removing GitHub unlinks the account; removing a vendor server deletes the
  row and its grant.
- Only `integration_catalog` depends on this crate; never depend on
  `source_custom`.
