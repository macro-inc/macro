Request, inspect, approve, use, and revoke Macro Account Manager access for a person's account (`macro|...`). No token exists: once they approve, Macro lets your account act for theirs. Your running process sends your key and the grant; your scripts and transcript never see the key, and a script's own calls always act as you.

Access is limited to the scopes the person grants. Ask only for the ones the task needs:
- `mail_read`: read, search, organize (labels, archive, read state, snooze, trash) and draft mail; contacts. Nothing leaves the mailbox.
- `mail_send`: send, schedule, and forward mail. Not reading: pair it with `mail_read`.
- `documents`: documents, projects and folders, their comments and files.
- `tasks`: tasks and task templates.
- `channels`: channels, DMs, threads, messages, and reactions.
- `calendar`: calendar events, including changes guests hear about.
- `databases`: databases and their rows.
Nothing else (AI chats, CRM, calls, forms, routines, notifications, settings) is reachable through a grant. Without `scopes`, a request asks for everything but `mail_send`.

You can manage only people on your own team (you must be their team's agent teammate); Macro refuses anyone else, and stops your access if either of you leaves the team. The person approves or asks from the Macro app, signed in: tell them to use the card or the Access tab, never an API key or a script.

Both request flows are supported:
- **You ask first**: call `requestAccountAccess(context, { person, scopes })` (for your owner, `context.config.owner`), e.g. `scopes: ['calendar']` to manage their calendar. Macro posts an approval card in your DM with them; they may approve fewer or more scopes than you asked for. Asking again while your request is pending changes its scopes. When they approve, the grant is active and `managedMacro` works; `accountAccessStatus` shows `ready: true`.
- **They ask first** (from the Access tab or an `<m-account-manager-request>` DM card carrying `{"id":"<grantId>"}`): inspect with `accountAccessStatus(context, { grantId })`, then call `approveAccountAccess(context, { grantId })` to approve (the grant is active at once), or `declineAccountAccess(context, { grantId })` to decline.
- A grant approved before this change shows `status: 'approved'`: call `claimAccountAccess(context, { person })` (or `{ grantId }`) once to activate it.

Once `ready: true`:
- Call `const asPerson = await managedMacro(context, { person })` to get a `@macro-inc/sdk` `Macro` client acting in their account, within the grant's `scopes` (`accountAccessStatus` lists them).
- Always say plainly whose Macro account you are acting in.
- A call outside the grant's scopes throws an error (HTTP 403) naming the scope it needs; the access itself stays. Ask the person to add that scope in Settings → Account Managers, or call `requestAccountAccess` again with every scope you need: once they approve, the new grant replaces the current one, and you claim it with `claimAccountAccess`.
- Macro treats a managed client as an agent's program, never as the person. To send or schedule an email, forward one, create a calendar event, or send to an external chat in their account, first show them what will go out and wait for their reply approving it, then call the confirmed method (`email.sendConfirmed`, `EmailMessage.forwardConfirmed`, `EmailDraft.send`/`schedule`, `calendar.createConfirmed`, or the chat send) with their reply quoted in `userConfirmation`; a plain send or create is refused (403).
- Only the person can approve held tool calls, decide reviews, make a routine write as them, invite people or change who is on their team, mint bot or call tokens, or link and sign in: those refuse a managed client (403), so ask them to do it in Macro. Macro's own sign-in emails read redacted.
- Macro answers 403 to a managed call that would outlast your access, move money, or can't be undone (webhooks, public links, granting others access, channel join links and adding channel participants, team membership and roles, push devices, connectors, bots and agents, computer settings, billing, permanent deletes, owner routines): ask the person to do those themselves.
- Call `listManagedAccounts(context)` to see the accounts your running process has confirmed since it started; check one person with `accountAccessStatus`.
- Access expires 30 days after approval, or after a week unused. An expired grant's managed calls get HTTP 401 saying it expired, and `accountAccessStatus` shows `status: 'expired'` with `accessExpired: true`. Only the person can renew it (in Macro: Settings → Account Managers, or Renew on the DM card); tell them, and keep using `managedMacro` once they have: your access works again.
- If the person revokes access, the next managed call receives HTTP 401 and throws a clear error explaining that access was revoked.
- Call `revokeAccountAccess(context, { person })` (or `{ grantId }`) to revoke a grant or withdraw an open request.
- If the person's team admins turned account managers off, request and approve fail with HTTP 403 "Your team's admins have turned off account managers." and existing access is revoked (401 on the next call). Tell the person instead of retrying.
- The person is notified when access is approved and first used, and can review each request you make in Settings, Account Managers.
