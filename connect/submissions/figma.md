---
vendor: figma
apps: [figma]
state: submitted
portal: https://docs.google.com/forms/d/e/1FAIpQLSeeZyjrPS5sfRXLAOt6Ha-3gv1gRu4zhuWPYKh6ZsOkS9X2Kg/viewform
account: connect@macro.com
submitted: 2026-11-02
last_contact: 2026-12-01
next_action: Wait for Figma's self-serve MCP client registration (promised for Dec 2026; the 11-02 waitlist form gets contacted when it opens); then register Connect's dev and prod callbacks there, consent as connect@ on dev, tools/list and one real read
next_action_owner: agent
due: 2026-12-15
---

## Requirements

Figma advertises DCR (`https://api.figma.com/v1/oauth/mcp/register`) but
rejects unknown clients by `client_name` (403); custom OAuth apps cannot
request `mcp:connect`. Only clients in the Figma MCP catalog can connect.

- [ ] **Request channel:** the "join the waitlist" form linked from Figma's
  remote server docs:
  <https://form.asana.com/?k=kBG-ejRQTdY8x_H6a4vM3Q&d=10497086658021>
  (an Asana form; its fields render only in a browser, so they are not listed
  here). ([Remote server installation](https://developers.figma.com/docs/figma-mcp-server/remote-server-installation))
- [ ] **Second channel:** the catalog page says "apply to register your client
  for remote access, please reach out to your account team". Ask Macro's Figma
  account team, if Macro has one. ([MCP catalog](https://www.figma.com/mcp-catalog/))
- [ ] **Account type:** none stated; a Figma account for `connect@macro.com`
  is needed for conformance once approved.
- [ ] **App fields:** unknown until the form is opened; prepare the Draft
  below, which covers what Vercel's equivalent form asks.
- [ ] **Required pages:** none stated; have landing, privacy, and terms pages
  ready.
- [ ] **Domain verification, demo video, security review:** none stated.
- [ ] **Reviewer SLA:** none published; no public criteria.
- [ ] **User cap before approval:** zero; no Macro Connect user can connect
  until Figma approves.
- [ ] **Costs:** none stated.
- [ ] **Registration after approval:** unknown whether Figma allowlists a DCR
  `client_name` or issues a pre-registered client; ask in the request.

## Scopes

From `https://mcp.figma.com/.well-known/oauth-protected-resource` and
`https://api.figma.com/.well-known/oauth-authorization-server` (2026-10-30):
both advertise only one scope.

- `mcp:connect`: the only scope the Figma MCP server accepts; grants the
  server's tools.

## Draft

| Field | Value |
| --- | --- |
| Contact name | Eric Hayes |
| Contact email | connect@macro.com |
| Company name | Coparse, Inc. dba Macro |
| Company URL | https://macro.com |
| Client name | Macro Connect |
| Client description | Macro Connect gives products first-party access to their users' tools: it connects users to each vendor's own MCP server over the vendor's OAuth, through OAuth apps Macro Connect owns and operates. Macro is its first customer. *(from plan.md, needs approval)* |
| Expected users | NEEDS-HUMAN: whether to state Macro's current Figma connection count (38) |
| Transport | Streamable HTTP |
| Auth | OAuth 2.1 with PKCE (S256); DCR `client_name` "Macro Connect", or a pre-registered client if Figma prefers |
| Redirect URI(s) | NEEDS-HUMAN: `connect_api` production host and callback path |
| Documentation link | NEEDS-HUMAN: public docs page, if any |
| Logo | NEEDS-HUMAN: logo URL (SVG or high-resolution PNG) |
| Test instructions | NEEDS-HUMAN: Macro test account; then: sign in, open Connections, connect Figma, ask the assistant to describe a frame from a shared file URL |

## Log

- 2026-10-30: Record created from [the research](../docs/research/vendor-auth.csv).
- 2026-10-30: Found the request channel (waitlist form linked from Figma's
  remote server docs; catalog page also points to the account team), confirmed
  `mcp:connect` as the only scope from live metadata, drafted offline. Nothing
  submitted.
- 2026-11-02: The Asana waitlist form is deprecated; it points to a Google
  Form, "Figma Remote MCP Server Access Request". Figma says it has paused
  adding public MCP clients, with no timeline, and uses requests to
  prioritize. Submitted it (recorded): Eric Hayes, Engineer, Macro Connect;
  Coparse, Inc. dba Macro; client Macro Connect, part of our product, link
  `https://connect-dev.macro.com/demo`; Read Only tools; demand: 38 Macro
  users with Figma connected; timeline November 2026; registration options
  and redirect URIs in the notes. Further evidence goes to
  the MCP team address on its form confirmation page.
- 2026-11-02: Sweep: no reply in connect@macro.com. Next check 2026-11-09.
- 2026-11-05: Dev moved to `connect.dev.macro.com`. This filing quotes the old callback, `connect-dev.macro.com`, which stays served, so nothing filed changes. When this goes live, its id goes in `legacyCallbackApps` until the console has the new callback.
- 2026-11-05: `/demo` now takes a @macro.com sign-in, so this filing's demo link lands on a sign-in page that names connect@macro.com for reviewers. Nothing filed changes, and this app is not live, so no reviewer could have connected it there anyway. If a reviewer asks for access, show it from a staff sign-in (screen share or recording); outside addresses stay out.
- 2026-11-05: The dev demo is gone, so the `/demo` link in this filing no longer serves anything. What was filed stands as filed; the vendor was not contacted. If a reviewer asks for access, it has to be shown another way.
- 2026-11-06: Sweep, nothing changed. There is no portal to read: filed through a Google Form, which gives no status. Read instead: the form still says Figma has paused adding new MCP clients; the MCP catalog names no Macro; the remote server docs still say only catalog clients can connect. Searched all of connect@'s Gmail, spam and trash included, from 2026-11-05 04:45Z: nothing from Figma.
- 2026-11-07: Sweep, nothing changed. No portal to read (Google Form, no status). The MCP catalog still names no Macro; the remote server docs still say only catalog clients can connect, with a waitlist to request access. Live metadata still offers only Figma's own registration endpoint, no CIMD. No Figma mail in connect@ since 11-06. Next check by due, 2026-11-09.
- 2026-11-08: Sweep, nothing changed. No portal to read (Google Form). The MCP catalog still names no Macro and still points new clients at a waitlist; live metadata still offers only Figma's own registration endpoint, no CIMD. No Figma mail in connect@ since the 11-07 sweep. Due stays 2026-11-09.
- 2026-11-09: Sweep, nothing changed in what gates us. No portal to read (Google Form). The MCP catalog still names no Macro and still sends new clients to their account team; the remote server docs still say only catalog clients can connect, with a waitlist. Live metadata still offers only Figma's own registration endpoint, no CIMD. First noted here (when it appeared isn't known): the authorization server also lists the `jwt-bearer` grant with the `id-jag` grant profile (enterprise identity assertion), which changes nothing for an unlisted client. Vendor mail not checked in this sweep. Figma paused new clients with no timeline, so the next check is weekly: 2026-11-16.
- 2026-11-10: Sweep, nothing changed. No portal to read (Google Form). The remote server docs still say only catalog clients can connect, with a waitlist; the MCP catalog still names no Macro and still sends new clients to their account team. Live metadata unchanged: Figma's own registration endpoint, `jwt-bearer` with the `id-jag` profile, no CIMD. Vendor mail not checked in this sweep. Due stays 2026-11-16.
- 2026-11-11: Sweep, nothing changed. No portal to read (Google Form). No Figma mail in connect@ since filing (mail log checked back to 2026-11-06, filtered mail included). Live metadata unchanged: Figma's own registration endpoint, `jwt-bearer` with the `id-jag` profile, no CIMD. Due stays 2026-11-16.
- 2026-11-12: Sweep, no change. No portal (Google Form). Live metadata unchanged: Figma's own registration endpoint, `jwt-bearer` with the `id-jag` profile, no CIMD. The only Figma mail since 11-11 is sales outreach (03:20Z), not the MCP team. Due stays 2026-11-16.
- 2026-11-13: Sweep, no change. No portal (Google Form). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. The only Figma mail is a follow-up of the 11-12 sales outreach (15:02Z), not the MCP team. Due stays 2026-11-16.
- 2026-11-14: Emailed Figma's account executive, the person behind the 11-12 and 11-13 sales outreach, as Tod from connect@: who Macro Connect is (Coparse, Inc. dba Macro), asked to be added as an MCP client of Figma's remote server, gave the dev and prod callbacks (`connect.dev.macro.com/v1/oauth/callback`, `connect.macro.com/v1/oauth/callback`), and asked her to pass it to whoever owns the MCP client catalog. Figma's catalog page sends new clients to their account team. A reply in her thread was refused (the sales sequence carries List-Unsubscribe), so it went as a new thread; no published MCP or partnerships address exists. Mail id `1a1d871304c3d116`. Due 2026-11-21.
- 2026-11-16: Sweep, no change. No portal (Google Form). No reply from the account executive or anyone at Figma since the 11-14 mail (mail log, filtered mail). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. Due stays 2026-11-21.
- 2026-11-18: Sweep, no change. No portal (Google Form). No Figma mail since 11-16 (mail log, filtered mail); no reply from the account executive. Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. Due stays 2026-11-21.
- 2026-11-18 ~17:58Z: The account executive answered (thread `1a1d871304c3d116`): the MCP client catalog stays closed; a self-serve client registration is planned for Dec 2026 and everyone on the waitlist form is contacted when it opens. We filled that form 11-02. She also pitched Figma Connectors (our server inside Figma's agent): not our direction. Not replied.
- 2026-11-19: Sweep, no change. No portal (Google Form waitlist). No Figma mail since that answer (mail log, filtered mail). Next is Figma's self-serve registration; due moved to 2026-12-15, after the month it's promised for starts.
- 2026-11-23: Sweep, no change. No portal (Google Form waitlist). No Figma mail since the 11-18 answer (mail log, filtered mail). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. Due stays 2026-12-15.
- 2026-11-24: Sweep, no change. No portal (Google Form waitlist). No Figma mail since the 11-18 answer (mail log, filtered mail). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. Due stays 2026-12-15.
- 2026-11-25: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. Due stays 2026-12-15.
- 2026-11-26: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. No Figma mail. Due stays 2026-12-15.
- 2026-11-27: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. No Figma mail. Due stays 2026-12-15.
- 2026-11-28: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. No Figma mail. Due stays 2026-12-15.
- 2026-11-29: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. No Figma mail. Due stays 2026-12-15.
- 2026-11-30: Sweep, no change. No portal (Google Form waitlist). Live metadata unchanged: own registration endpoint, `jwt-bearer`, no CIMD. No Figma mail. Due stays 2026-12-15.
- 2026-11-30 16:08Z: Figma Support answered the 11-16 ask (thread 1a1e58bd231a6f8b) with plan-admin boilerplate: they act only for the plan admin's address, or once connect@ is a plan admin. They read it as a plan change. The thread's mail is Auto-Submitted, so a reply there is refused.
- 2026-12-01 ~01:20Z: No Figma account, so the help.figma.com request can't be commented on, and Figma publishes no partnerships address (its catalog says "your account team"). Started a new thread to support at figma.com from connect@ (message 1a22f28ea1739506): no plan change wanted, this is MCP client registration (`/v1/oauth/mcp/register` 403s client_name "Macro Connect"), callbacks on connect.macro.com and connect.dev.macro.com, 38 Macro users on Pipedream today; asked who owns it or a rough date for self-serve. Live metadata unchanged (own registration endpoint, `jwt-bearer`, no CIMD). Due stays 2026-12-15.
- 2026-12-03: Sweep, no change. No reply to the 12-01 mail (1a22f28ea1739506); no Figma mail. Live metadata unchanged (own registration endpoint, `jwt-bearer`, no CIMD); register still 403s client_name "Macro Connect". Due stays 2026-12-15.
- 2026-12-04: Sweep, no change. No portal (Google Form waitlist); no reply to the 12-01 mail, no Figma mail. Live metadata unchanged (own registration endpoint, `jwt-bearer`, no CIMD); register still 403s client_name "Macro Connect". Due stays 2026-12-15.
- 2026-12-05: Sweep, no change. No portal (Google Form waitlist); no reply to the 12-01 mail, no Figma mail. Live metadata unchanged (own registration endpoint, `jwt-bearer`, no CIMD); register still 403s client_name "Macro Connect". Due stays 2026-12-15.
