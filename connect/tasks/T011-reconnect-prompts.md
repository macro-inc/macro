# T011: Reconnect prompts

Macro-side, like T010: it changes Macro crates and the web app, and reaches
Connect only through `connect_client` and `MacroConnect`. Up as
macro-inc/macro#9476.

## Goal

A user with the `macro-connect` flag on runs on Connect alone, so their
Pipedream rows are hidden and refused. An app they had connected must not just
vanish: they see one clear "Reconnect" prompt and move it in one click.

Pipedream does not export grants, so every moved connection is a new consent.

## Decisions

The first draft of this spec predated Connect-alone (T010's rework) and is
replaced by these:

- **A separate endpoint, not `needs_reconnect` on the list.**
  `GET /pipedream/mcp/reconnects` lists enabled Pipedream rows for apps Connect
  serves. About twenty web surfaces read the connections list as "connected";
  these rows aren't usable, so they stay out of it.
- **No two-record handover.** One row per user and app:
  `complete_connect_connection` overwrites it, then revokes the Pipedream grant.
- **No retry sweep.** A failed revoke is logged. With the row overwritten there
  is nothing left to retry from, and the grant dies when Pipedream is cancelled.
- **Metrics are the table.** What's left per app is the `provider = 'pipedream'`
  rows; each handover logs one line.

## Done when

- Tests: the listing (provider, enabled, app served), the prompt clearing after
  reconnect, the row and banner starting the Connect flow.
- Result: with a Pipedream Linear row and the flag on, Settings shows Reconnect;
  reconnecting creates the Connect row, deletes the Pipedream account, and Linear
  tools still list from chat. Not yet run: needs Macro dev on Connect dev.

## Out of scope

Removing Pipedream code, email or in-chat nags, and anything in Connect's own
repo beyond the catalog it already serves.
