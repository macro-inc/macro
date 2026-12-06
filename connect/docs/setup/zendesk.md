# Zendesk: setup for an account's admin

Zendesk's MCP server only takes OAuth clients Zendesk has approved, and it
hasn't approved Macro Connect's yet (asked 2026-11-11). Until it does, each
Zendesk account brings its own: an OAuth client and an External AI connection,
made once by an admin. After that everyone on the account connects with just
the subdomain.

You need: admin access to the Zendesk account, and External AI, which Zendesk
offers as early access.

## 1. Make the OAuth client

1. In Admin Center, open **Apps and integrations > APIs > OAuth clients** and
   add a client.
2. Any name. Give it a unique identifier, such as `macro_connect`.
3. Client kind: **Confidential**.
4. Redirect URL: `https://connect.macro.com/v1/oauth/callback`
5. Save. Copy the identifier and the secret. Zendesk shows the secret once.

## 2. Make the connection

1. In Admin Center, open **AI > External AI**. Accept the early access terms if
   Zendesk asks.
2. **Add connection > Bring your own provider**.
3. Name it Macro Connect, choose the OAuth client from step 1, and pick the
   tools and the people who may use it. People you leave out can't use it.
4. Save, and copy the connection's URL. It looks like
   `https://yourcompany.zendesk.com/mcp/01ABC...`.

## 3. Give them to Macro Connect

1. In the app you use Macro Connect through, click Connect for Zendesk.
2. Enter your subdomain. The next page asks for the connection URL, the client
   identifier, and the secret.
3. Sign in to Zendesk and allow access. That sign-in is what proves the client
   works; nothing is kept for your account until it succeeds.

The secret is stored encrypted and is never shown again.

## Later

- **Rotating the secret or replacing the connection:** start a Zendesk connect,
  enter the subdomain, and choose "Set up or replace this account's Zendesk
  connection". People connected through the old client keep working until
  Zendesk stops honoring it; then they connect again.
- **Sign-in says "No such client":** the identifier doesn't match the OAuth
  client, or the client was deleted.
- **Sign-in works but connecting fails:** usually the secret. Enter it again.
- **A user's tools are missing or calls are refused:** the connection in
  External AI decides which tools exist and who may use them.
- **Access tokens** last 30 minutes; Connect refreshes them.
