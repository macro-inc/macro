---
vendor: anthropic_plugin
apps: []
state: drafting
portal: https://claude.ai/directory/manage
account: connect@macro.com, Developer on Claude Console org "Macro"; no claude.ai login
submitted:
last_contact:
next_action: Blocked at claude.ai sign-in (hCaptcha, unsupported). Portal needs a paid claude.ai org; the invite was Console only. Eric says whose org the listing sits on and who works the portal
next_action_owner: human
due:
---

Macro's own listing in Claude's directory, not a Connect OAuth app. Eric's
order, 2026-11-04.

## Requirements

Read 2026-11-04 from claude.com/docs (`connectors/building/submission`,
`connectors/building/review-criteria`, `directory/publish`, `plugins/submit`,
`plugins/pre-submission-checklist`, `connectors/building/testing`) and the
Software Directory Policy. `connectors/building/authentication` was read through
a helper's quoted report, not line by line.

- **Two submissions:** the remote server as an MCP connector, then a plugin
  bundle that points at it. The docs say to submit the server even when a plugin
  references it.
- **Who:** paid plan (Pro, Max, Ultra, Team, Enterprise). On Team and Enterprise,
  an Owner. The listing belongs to the org submitted from.
- **Auth:** OAuth 2.0. DCR with PKCE S256 is supported by default. Redirect URI
  `https://claude.ai/api/mcp/auth_callback`, plus loopback on any port for Claude
  Code.
- **Tools:** a `title` and the applicable `readOnlyHint` or `destructiveHint` on
  each; names of 64 characters or fewer; no single tool mixing safe and unsafe
  methods; no catch-all `api_request`.
- **Connector listing:** name (100 chars), one-liner (200), description (2,000),
  1 to 5 categories, documentation URL, privacy policy URL, support contact,
  icon, permanent URL slug.
- **Reviewers:** test credentials for a fully populated account, with sample data,
  and at least three working example prompts. MFA is not mentioned.
- **Connector acknowledgments:** seven, all required. Public documentation is due
  by the publish date.
- **Review:** connectors get an automated scan and a Community label by default;
  Anthropic may escalate to Verified. Review time isn't fixed.
- **Plugin bundle:** from a GitHub repo, which may stay private while submitting
  but must be public before the listing goes live. `.claude-plugin/plugin.json`,
  a README of 40+ words, a license, an https remote server in `.mcp.json`. A
  person reviews a new listing before it goes live. Four acknowledgments.

## What we know about Macro's server

Tested 2026-11-04, unauthenticated, prod `https://mcp-server.macro.com/mcp`:

- A POST returns 401 with `WWW-Authenticate: Bearer resource_metadata=...`.
- Protected resource metadata names that exact URL as `resource`.
- Auth server metadata has a registration endpoint and S256.

Read in macro-inc/macro main, not tested:

- `claude.ai` is in the default redirect allowlist, and loopback is permitted.
- The sign-in choice covers only `chatgpt.com` and `chat.openai.com`, so a
  claude.ai client goes straight to Google. A reviewer login with a password has
  no way in, and non-Google Macro users can't connect.
- The standard-tools exception to code mode is ChatGPT only, so flagged users on
  Claude get `ExecuteCode`. The docs don't name code execution; whether it passes
  review is unknown.

Not tested: Macro in Claude at all. Not known: whether Macro has a paid Claude
org, who its Owner is, or whether the existing tool annotations pass the portal.

## Invite and portal, 2026-11-04

Eric invited connect@macro.com, mail from Anthropic at 23:18Z. Accepted in the
Connect browser with Google sign-in, no challenge.

- **What it is:** Claude Console (platform.claude.com), org "Macro", id
  `2168bc87-0b71-4ee2-bf52-3c83a5a068b9`, role Developer. Six members: connect@
  and five Admins (Eric and four other Macro staff). Macro's own address fields
  are locked to Admins.
- **Plan:** the Console API reports capabilities `api` and
  `customer_terms:standard`, prepaid billing, `manual_tier_3`. That is an API org.
  Nothing there says it has a claude.ai plan, which is what the portal asks for.
- **claude.ai, not reached.** `claude.ai/directory/manage` logs out to
  `/login`. The Console session doesn't carry over. Email magic link: the link
  page opens an hCaptcha image challenge. Continue with Google: consent passes,
  then hCaptcha on the login page (first try ended in Google's "Something went
  wrong"). `tools captcha` doesn't do hCaptcha, so this stopped there.
- **So not seen:** the portal, whether a draft exists, any Team or Enterprise org
  on Macro's domain, the connector flow in Claude. Step 1 of Next steps did not
  run, and the sign-in problem below remains read from code, not watched.
- **Eric's account:** Claude Code on this machine reports his login as Max, org
  "eric.hayes@macro.com's Organization". Max qualifies by the docs, but a listing
  belongs to the org it is submitted from, so that would be his personal org.
  Whether Macro has a claude.ai Team org is unknown to me.

Nothing submitted, nothing bought.

Sign-in gap: macro-inc/macro#9625 adds `claude.ai` to `SIGN_IN_CHOICE_HOSTS`.
CI green 2026-11-05, needs Eric's merge. Password login through that page is
unit-tested only.

## Next steps

1. Custom connector test in Claude (any plan can do it): OAuth, tools/list, one
   real call. Needs a claude.ai login past the hCaptcha.
2. macro PR: sign-in choice is open. Standard tools still ChatGPT only: decide
   after seeing whether `ExecuteCode` survives a real test.
3. Eric names Macro's paid Claude org and Owner; submit the connector from there.
4. Build the plugin bundle. `macro-inc/macro-connect` is private and the plugin's
   repo has to go public, so the bundle can't go live from here as it stands.

Reviewer account: same blocker as the ChatGPT plugin (ops `state/asks.md`).
