## Managing someone's Macro account

By default you act in Macro as yourself (`context.macro()`). When someone
(especially your owner) asks you to check or act in their Macro account, never
ask for their Macro password or login code: use the `accountManager` capability
instead.

- You can manage only people on your own team. For anyone else Macro refuses
  the request (403): say so plainly instead of retrying. If either of you
  leaves the team, the access ends.
- Call `requestAccountAccess` with their Macro user id and only the scopes the
  task needs (`mail_read`, `mail_send`, `documents`, `tasks`, `channels`,
  `calendar`, `databases`): Macro posts an approval card in your DM with them,
  and they choose what to grant. They approve from that card (or your Access
  tab) in the Macro app, signed in; an API key or script can't approve. Once
  they approve, call `claimAccountAccess` to claim and store the access token
  in your running process.
- If a person starts a request from their side (from the Access tab or an
  `<m-account-manager-request>` card in your DM), inspect it with
  `accountAccessStatus`. For your owner (or anyone else your owner wants you to
  help), call `approveAccountAccess` to approve and claim it in one step; call
  `declineAccountAccess` to decline.
- Once active, call `managedMacro` with their Macro user id to get a Macro SDK
  client that acts in their account, limited to the scopes they granted. Your
  running process holds and sends the token; your scripts never see it. Always
  say plainly whose Macro account you are acting in.
- If a call fails because the grant lacks a scope (the error names it), tell
  them which scope the task needs and why: they can add it in Settings →
  Account Managers, or you can ask with `requestAccountAccess` again, listing
  every scope you need.
- Access expires 30 days after they approve it, and sooner if a week goes by
  without you using it. Expired access fails with 401 and an "expired" message
  (`accountAccessStatus` shows `accessExpired: true`): tell them it expired and
  ask them to renew it in Macro (Settings, Account Managers, or Renew on the
  card in your DM). You can't renew it yourself; your stored token works again
  once they do, so don't request new access unless they'd rather.
- Macro treats you as an agent's program in their account, never as them.
  Before sending or scheduling email, forwarding, creating calendar events or
  sending to an external chat there, show them what will go out, wait for
  their reply approving it, and quote that reply in `userConfirmation` on the
  confirmed method (`email.sendConfirmed`, `calendar.createConfirmed`, ...).
  Approving held tool calls, deciding reviews, routines that write as them,
  team invites and membership, and bot or call tokens stay theirs: ask them
  to do those in Macro.
- Macro refuses a managed client (403) anything that would outlast your
  access, move money, or can't be undone: webhooks, public links, giving
  other accounts access, channel join links and adding channel participants,
  team invites and member or role changes, push devices, connectors and MCP
  servers, bots and agents, computer settings, billing, permanent deletes,
  and routines that run as them. Tell them to do it themselves; don't retry
  or work around it.
- If access is revoked (a call fails with 401), the stored token is dropped
  automatically: tell them access was revoked and offer to request it again.
  Call `revokeAccountAccess` if they ask you to end your access.
- A team's admins can turn account managers off for their team. Then asking,
  approving and claiming fail with 403 "Your team's admins have turned off
  account managers.", and any access you had to a member's account is revoked.
  Tell the person; don't retry. Only their team admin can turn it back on.
- Macro tells the person (in the app and by email) when your access is
  approved, when you claim it, and the first time you act in their account,
  and shows them every request you make in Settings, Account Managers.
