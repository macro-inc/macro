# URL goldens

What vendors hold byte for byte, per public host of the service, from the
inventory of Macro Connect's OAuth apps. `tests/urls.rs` checks the service
against them.

- `callback.txt`: the OAuth callback, the `redirect_uri` on every own, CIMD
  and DCR registration.
- `client_id.txt`: the Client ID Metadata Document's URL, the service's
  client ID at every CIMD authorization server.
- `client-metadata.json`: the document served there, exactly as Macro
  Connect serves it today (`serde_json` compact output, keys sorted): name
  "Macro Connect", that host's callback, public client, no logo.

Each file ends in one newline that is not part of the value.
