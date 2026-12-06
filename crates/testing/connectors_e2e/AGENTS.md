# connectors_e2e

End-to-end suite for integrations (`crates/integrations/connectors`): Macro on dev, driven
through its public API and an agent session, as two test accounts, against the
real Pipedream, Macro Connect, a native MCP server and the GitHub link.
`tests/connectors.rs` holds the scenarios. An agent check ends its turn with a
`CONNECTORS-E2E <nonce> tools=… called=… ok=…` line and archives the session.

## Settings

Without both API keys every scenario prints `SKIP` and passes; a scenario whose
fixture is unset skips the same way. CI reads secrets and repository variables
(`.github/workflows/connectors_e2e.yml`):

- Secrets: `CONNECTORS_E2E_FLAGGED_API_KEY` (account on `macro-connect`),
  `CONNECTORS_E2E_UNFLAGGED_API_KEY` (off the rollout),
  `CONNECTORS_E2E_ALERT_BOT_TOKEN`.
- Variables: `CONNECTORS_E2E_CONNECT_APP` and `CONNECTORS_E2E_PIPEDREAM_APP`
  (app slugs connected per account), `CONNECTORS_E2E_GITHUB_LINKED`
  (non-empty when linked), `CONNECTORS_E2E_MCP_SERVER_URL` (no sign-in),
  `CONNECTORS_E2E_NOTION_PAGE`, `CONNECTORS_E2E_ALERT_WEBHOOK_URL`.

## Checks

- `cargo nextest run -p connectors_e2e` (unit tests; the default profile leaves
  the scenarios out).
- `just connectors-e2e` with the settings exported, against dev.
- CI: `gh workflow run connectors_e2e.yml --ref <branch>`; nightly 05:00 UTC.

## Gotchas

- Removing a hosted connection revokes it at the vendor, so
  `removing_a_hosted_connection_disconnects_it` is `#[ignore]`d: run it by hand
  (`just connectors-e2e --run-ignored only`), then reconnect in Settings.
- The scenarios share two real accounts, so the `connectors-e2e` nextest
  profile runs one at a time; never run them in the default profile.
- Never put keys, emails or user ids in code or commits.
- A scenario restores what it changed (re-enables, removes the server it
  added) even when it fails, so the next run starts clean.

Rules: `rules/ast-grep/rust-macro-connect-flag-in-policy.yml`,
`rules/ast-grep/ts-connection-state-through-connectors-queries.yml`; alerts:
`docs/development/ci.md`.
