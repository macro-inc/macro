Request, inspect, approve/claim, use, and revoke Macro Account Manager access for a person's account (`macro|...`). Your running process claims, stores, and sends the account-manager API token; your scripts and transcript never see it, and scripts cannot call `claimToken()` directly.

Both request flows are supported:
- **You ask first**: call `requestAccountAccess(context, { person })` (for your owner, `context.config.owner`). Macro posts an approval card in your DM with them. When they approve, call `claimAccountAccess(context, { person })` (or `{ grantId }`) once to claim and store the token.
- **They ask first** (from the Access tab or an `<m-account-manager-request>` DM card carrying `{"id":"<grantId>"}`): inspect with `accountAccessStatus(context, { grantId })`, then call `approveAccountAccess(context, { grantId })` to approve and claim in one step, or `declineAccountAccess(context, { grantId })` to decline.

Once `ready: true`:
- Call `const asPerson = await managedMacro(context, { person })` to get a full `@macro-inc/sdk` `Macro` client acting in their account (email, documents, channels, tasks, calendar, databases, search).
- Always say plainly whose Macro account you are acting in.
- Call `listManagedAccounts(context)` to see which accounts currently have stored access on this computer.
- If the person revokes access, the next managed call receives HTTP 401, drops the stale stored token automatically, and throws a clear error explaining that access was revoked.
- Call `revokeAccountAccess(context, { person })` (or `{ grantId }`) to revoke a grant or withdraw an open request and remove the stored token.
