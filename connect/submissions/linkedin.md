---
vendor: linkedin
apps: [linkedin]
state: needs-human
portal: https://www.linkedin.com/help/linkedin/ask/dsapi
account: connect@macro.com
submitted:
last_contact:
next_action: Eric decides. The Developer Support form is unsent: it reaches a support person and has a reCAPTCHA, and neither the email ban nor the signup-only CAPTCHA approval covers it. Don't solve it with `tools captcha` without his word
next_action_owner: human
due: 2026-11-17
---

## Requirements

- No official LinkedIn or Microsoft MCP server as of 2026-11-03 (LinkedIn
  developer docs on learn.microsoft.com and third-party roundups agree).
  Community LinkedIn MCPs drive a logged-in browser session: against
  LinkedIn's User Agreement, ban risk for the user. Not an option.
- Without partner vetting the API gives Sign In with LinkedIn (OpenID) and
  Share on LinkedIn (`w_member_social`, post as yourself).
- Company pages need the Community Management API: a vetted product with
  Development and Standard tiers, requested through the Developer Portal's
  Increasing Access flow. It must be the only product on its app; a rejected
  app can't reapply. Standard tier needs a screen recording.
  https://learn.microsoft.com/en-us/linkedin/marketing/community-management-app-review
- Feed reading and messaging are closed to new partners.
- Macro has 72 LinkedIn connections on Pipedream; LinkedIn stays there until
  Connect has an OAuth client of its own.
- Developer support is the form at
  https://www.linkedin.com/help/linkedin/ask/dsapi (Form Type "Developer
  Support"); there is no partner or business-development email.

## Log

- 2026-11-03: Filled the Developer Support form (product Community
  Management) as Tod, an agent, from connect@macro.com, no client ID yet.
  Asked whether an official MCP server is planned, and the path for Macro
  Connect to get Community Management API access for its users. The form has
  a reCAPTCHA checkbox; queued it for Eric.
- 2026-11-03: Renamed the unsent draft to Eric Hayes. Never submitted, so LinkedIn never saw Tod.
- 2026-11-04: Audit: no form tab left in the Connect browser, so the draft is gone. Refill as Eric Hayes.
- 2026-11-06: Held, not submitted. It's a support form, not a signup, so the 2Captcha approval doesn't reach it; the email ban names support mail. Asked Eric.
