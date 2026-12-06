---
vendor: float
apps: [float]
state: approved
portal: none; email to support at float.com from connect@macro.com
account: team "Macro" at macro.float.com (Eric Hayes / connect@macro.com, Account Owner; 30-day Pro trial from 2026-11-16, no card)
submitted: 2026-11-13
last_contact: 2026-12-02
next_action: "Live since 2026-12-02. The test team's Pro trial on macro.float.com ends ~2026-12-16: before then, keep it readable for the scheduled live check (see whether it drops to a free plan or locks; buy the smallest seat if it locks)"
next_action_owner: agent
due: 2026-12-14
---

## Requirements

Float runs its own MCP server, `https://mcp.float.com/mcp` (beta, read-only),
found in batch 9. Its authorization server takes DCR and CIMD
(`client_id_metadata_document_supported: true`, scope `basic`), but
`/authorize` checks the redirect URI against an allowlist of approved
providers: Connect's dev callback gets `invalid_request` "Redirect URI ...
does not match allowed patterns", for a DCR client and for Connect's CIMD
document alike; prod's callback is refused the same way. localhost, ChatGPT,
Claude, and vscode.dev pass. Float's
[MCP beta article](https://support.float.com/en/articles/12688168-float-mcp-beta)
says to send Support the full error so they can add the provider. Only Account
Owners and default Admins can connect.

## Log

- 2026-11-13: Probed (`.well-known/oauth-protected-resource/mcp`, AS metadata
  at `mcp.float.com`), registered a DCR client, hit the allowlist. Asked
  support at float.com to allowlist `connect.macro.com` and `connect.dev.macro.com`
  callbacks (mail 1a1d508474de3660). Pending entry `crates/connect_registry/apps/float`.
  Wanted by a Macro admin's customers.
- 2026-11-13 ~15:40Z: Sweep, no change. No portal (email). `/authorize` with Connect's dev CIMD client and dev callback still answers `invalid_request` "does not match allowed patterns". No reply from Float Support yet (sent 13:10Z). Due stays 2026-11-20.
- 2026-11-16: Float Support (thread 1a1d508474de3660) asked for contact from an
  address on a Float team, or a team URL, before acting. Signed up a free trial
  team as Eric Hayes / connect@macro.com: macro.float.com, Account Owner. Replied
  from connect@ with the team URL and both callbacks (prod and dev), noting
  Connect is an MCP client like ChatGPT and Claude. Due stays 2026-11-20.
- 2026-11-16 08:19Z: Float Support (same thread): Float MCP is in beta; they opened a ticket to add Macro to the approved providers and will notify us. No date.
- 2026-11-16 ~17:30Z: Sweep, no change since that answer. No portal. Due stays 2026-11-20.
- 2026-11-18: Sweep, no change. No portal; no Float mail since Float support's 11-16 answer (mail log, filtered mail). Due stays 2026-11-20.
- 2026-11-19: Sweep, no change. No portal; no Float mail since Float support's 11-16 answer that a ticket is open to add Macro to the approved providers (mail log, filtered mail). Not on dev's previewApps yet: nothing to consent against until they say it's done. Due moved 2026-11-20 -> 2026-11-24 (a beta allowlist ticket with no date; one week since their answer).
- 2026-11-20: Sweep, no change. No portal; no Float mail since Float support's 11-16 answer (mail log, filtered mail). Due stays 2026-11-24.
- 2026-11-21: Sweep, no change. No portal; no Float mail since Float support's 11-16 answer (mail log, filtered mail). Due stays 2026-11-24.
- 2026-11-22: Sweep, no change. No portal; no Float mail since Float support's 11-16 answer (mail log, filtered mail). Due stays 2026-11-24.
- 2026-11-23: No Float mail since Float support's 11-16 answer (mail log, filtered mail). `/authorize` with Connect's dev CIMD client and dev callback, and prod's, still answers `invalid_request` "does not match allowed patterns". Followed up on the thread from connect@ with the error and both callbacks, asking for a date. Due moved 2026-11-24 -> 2026-11-30. Trial on macro.float.com ends ~2026-12-16.
- 2026-11-23 ~07:50Z: Sweep, no change since the 06:04Z follow-up. No portal; no Float mail after it (mail log, filtered mail). Not mailed again. Due stays 2026-11-30.
- 2026-11-24: Float Support answered the 11-23 follow-up at 09:10Z: no update yet, a new provider takes time, and they will write when engineering has one. No date. Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-25: Sweep, no change. No portal (Support by email). `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-26: Sweep, no change. No portal (Support by email); only marketing mail from Float since 11-24. `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-27: Sweep, no change. No portal (Support by email); no Float mail. `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-28: Sweep, no change. No portal (Support by email); no Float mail. `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-29: Sweep, no change. No portal (Support by email); no Float mail. `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Not on previewApps; not mailed again. Due stays 2026-11-30.
- 2026-11-30 ~00:37Z: Due today. No Float mail since Float support's 11-23 09:10Z "no updates yet" (mail log). `/authorize` with Connect's dev and prod CIMD clients and callbacks still answers 400 `invalid_request` "does not match allowed patterns". Followed up once on the thread from connect@, asking for a rough date and noting the macro.float.com trial ends ~12-16. Not on previewApps. Due moved 2026-11-30 -> 2026-12-07.
- 2026-12-01 12:14Z: Float Support answered the 11-30 follow-up (mail 1a23186e0f0e7064): a holding reply, they're asking engineering about the redirect allowlist. No date. Nothing to answer. Due stays 2026-12-07.
- 2026-12-02: Float Support (mail 1a235b1a7889049f) said Connect's dev and prod callbacks are allowlisted. Checked: `/authorize` with Connect's dev and prod CIMD clients now redirects to Float's login (was 400). Put float on dev's `previewApps`, consented as connect@ on macro.float.com (one Allow screen, scope `basic`), live check on dev: `PASS float: 19 tools, get_people_list ok`. Went live. Thanked Float on the thread.
- 2026-12-03: Listing confirmed: float is `live` in the dev and prod catalogs; the scheduled checks pass on both (prod 12-02 22:44Z: `PASS float: token refreshed, 19 tools, get_people_list ok`). Due stays 2026-12-14.
- 2026-12-04: Sweep, no change. macro.float.com shows "Pro trial, 13 days" (ends ~12-16, as expected); the scheduled checks pass on dev and prod (12-03 22:44Z: `PASS float: token refreshed, 19 tools, get_people_list ok`). Due stays 2026-12-14.
- 2026-12-05: Sweep, no change. macro.float.com shows "Pro trial, 11 days" (ends ~12-16, as expected); the scheduled checks pass on dev and prod (12-05 04:43Z and 06:08Z: `PASS float: token refreshed, 19 tools, get_people_list ok`). Due stays 2026-12-14.
