# lexical_client

The Rust HTTP client for `lexical_service`, plus a parser for Lexical's
markdown subset. Lexical node types are kept in step with the service and
`apps/web` by hand, not shared code. Check: `just rust-test -p lexical_client`.

## Gotchas

- Read a document an agent will see with `get_agent_markdown`: the lossless
  format whose `<m-*>` tags survive a write-back. `External` writes mentions as
  plain text; keep it for email, GitHub and routine-condition excerpts.
- `MarkdownSnapshotOptions` serializes pins as `initialPins`: omit them for the
  implicit defaults, send `[]` to clear them.
- `src/notion.rs` request types are hand-copied: keep them in step with
  `services/lexical_service/src/endpoints/notion-snapshot.ts`. Empty optional
  database occurrence arrays stay omitted for existing callers; the importer
  verifies link destinations before `notion_link_delta`.
- `LexicalClient::new` embeds `infra/local/certs/ca.pem` and trusts it only for
  `localhost`/`127.0.0.1` over HTTPS.
- The internal-access header (`x-internal-auth-key`) must match what
  `lexical_service` expects; it is not `macro_auth`'s header constant.
