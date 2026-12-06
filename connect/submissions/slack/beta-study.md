# Slack beta: the paid study

Draft for Respondent (User Interviews as fallback). Superseded as the proposal by the cheaper Prolific version (2026-11-25, last section); the Respondent draft stays as the fallback. Held for Eric's review (2026-11-18, below). Paying testers for a real test and feedback is a
grey area we chose: Slack's advice is partners or customers testing, and its
developer policy says nothing about incentives. Pay is for the test and the
feedback, never conditional on keeping the app.

**Type.** Unmoderated task, B2B, remote, 6 participants. About 20 minutes.
Incentive $75 each. Cost: Respondent charges $40 a participant for unmoderated B2B on Pay As You Go, so 6 x ($40 + $75) = $690, inside the $700; at $100 it would be $840.

**Title.** Try a Slack connector for your AI coding tool (20 min, paid)

**Description (public).** We're testing a way to give AI tools (Claude Code,
Cursor, Claude Desktop) access to a team's Slack through Slack's own OAuth.
You'll install our app in a Slack workspace you own or admin, use it from your
AI tool on real work for a few minutes, and answer five questions. We ask you to
keep the app installed for 6 weeks so it counts toward Slack's listing; you're
paid for the test and feedback either way, and you can remove it any time.

**Screener.**

1. Your role in a Slack workspace your team uses for real work: Owner / Admin
   (can install apps) [accept] / Member / I don't use Slack [reject]
2. How many people were active in that workspace in the past month?
   1-2 [reject] / 3-10 [accept] / 11-50 [accept] / 51+ [accept]
3. Is that workspace a test, sandbox or demo workspace? Yes [reject] / No [accept]
4. Which AI tools do you use at least weekly? (multi) Claude Code / Cursor /
   Claude Desktop / ChatGPT / Copilot / None. Accept with any of the first three.
5. Can you install a Slack app in that workspace today without asking anyone?
   Yes [accept] / No [reject]
6. Do you or your company use Macro (macro.com)? Yes [reject] / No [accept]
7. Are you willing to keep a test app installed in that workspace for 6 weeks
   (you're paid either way)? Yes [accept] / No [reject]

**Task, after acceptance.** The participant gets the tester page
([beta-tester.md](beta-tester.md)) with their id, and their key in a private
platform message. Steps: install, add to their AI tool, ask it at least two
real questions about their Slack, open the app's Home tab, fill in the form.

**Feedback form.**

1. Which AI tool did you use?
2. What did you ask it? (no message contents, just the kind of question)
3. Did it answer well? 1-5, and what was wrong if anything.
4. Anything confusing in setup?
5. Would you keep using it? Why or why not?

**Done when** the participant's workspace shows in Connect (active user on their
customer) and the form is in. Pay through the platform.

## On Respondent (2026-11-17)

Researcher account created (Eric Hayes, connect@macro.com, Google sign-in, Pay
As You Go: no subscription, no card on file yet; company set to Switchboard; the
team is "Macro Team" under the macro.com domain and can't be renamed there).
Draft project "Slack beta (Connect) - workspace owners/admins", online task,
saved, not launched: title, description, 7 screener questions (the AI tool
question can't require "one of" Claude Code, Cursor or Claude Desktop, so it
takes any tool and two trap answers; the description and the task require one).
Left for launch: audience targeting, 6 participants, $75 incentive, card. Held:
the tester path (this dev kit or Macro sign-up behind a gate) and the budget are
being settled first.

## Held for Eric's review (2026-11-18)

Eric, 2026-11-18: "yes you should add the feature flag. do not make this public / pay people until we can review this plan". Nothing published, nothing paid: the Respondent project is still an unlaunched draft (targeting step, no card).

Path changed to Macro sign-up (Eric, 2026-11-17: "You may pay people to sign up for macro and use your integration if you can figure out the right flags to not fuck the rest of the users"). The gate is in place: PostHog flag `macro-connect` (id 1027036) has a second release condition, static cohort 733965 "Connect Slack testers", empty; the Experimental Features condition is unchanged. A tester gets Connect only when added to that cohort by hand, after signing in to Macro once.

Proposed on go: first wave of 6 at $75 + Respondent's $40 = $690; screener as above minus the AI coding tool question, Q6 (already uses Macro) still rejects; the task becomes sign up at macro.com, connect Slack in Settings > Connections, ask Macro's agent two real questions about their Slack, open the Home tab, the form. Second wave of 6 only after the first wave's installs show up. Up to $600 over the month's $1k, per Eric's "we will expand your budget".

## Cheaper version: Prolific, ~$10 a tester (2026-11-25)

Rework after a call with a teammate (pay about $10 a head, gift card or cash; 10+ people). Still held: nothing launches and nothing is paid without Eric's go on this plan (2026-11-18).

**Marketplace.** Prolific, corporate pay-as-you-go: the reward plus a 42.857% platform fee on top ([pricing](https://researcher-help.prolific.com/en/articles/445239-what-is-your-pricing), updated 2026-10-09), minimum $8/hour ($12 recommended); a $10 reward for a 20-minute task is $30/hour. Prolific's own pre-screeners are free; participants screened out by our in-study questions get a small payment. Paid in the platform's cash, which is the "cash" in the ask; no gift cards to buy or mail.

Passed over: BetaTesting ($23-39 a credit, business-professional targeting costs more, work-account integrations look enterprise-only), Respondent at a $10 incentive (its $40 B2B fee alone is 4x the incentive, and B2B owners don't bite at $10), UserTesting (subscription), MTurk (no useful screening for workspace owners).

**Cost.** 12 completes (13 real is the target; 12 leaves room for 2 drop-outs on top of Macro's one): 12 x ($10 + $4.29) = $171.43, plus about $15 of screen-out payments: about $185. November's card has about $78 left ($98.26 verified 11-20, minus AgentMail's $20 on 11-22; Inworld and Telnyx reloads can take $15 more). So it runs on December's budget, from 2026-12-01, not November's.

**Screener (in-study, first page).** Same intent as above, tightened for "real":

1. Your role in a Slack workspace your team uses for real work every week: Owner / Admin (can install apps) [accept] / Member / no such workspace [reject]
2. When was that workspace created? Less than 2 months ago [reject] / 2-12 months [accept] / over a year [accept]
3. How many people posted in it in the past month? 1-2 [reject] / 3+ [accept]
4. Is it a test, sandbox, demo or personal workspace? Yes [reject] / No [accept]
5. Can you install a Slack app in it today without asking anyone? Yes [accept] / No [reject]
6. Which AI tool do you use at least weekly? Claude (desktop or claude.ai, paid) / Cursor / Claude Code [accept] / others only [reject]
7. Do you or your company use Macro (macro.com)? Yes [reject] / No [accept]

A screener answer is a claim, so the install is checked too (below).

**Task.** About 20 minutes, the Beta kit path (Connect directly, no Macro sign-up, no flag): open the participant's own Connect link, install the app in that workspace (Slack shows "App not approved by Slack": expected, said up front), open the App Home tab, add the personal MCP endpoint to their AI tool, ask it two real questions about their Slack, then the five-question form; the completion code is on the form's last page. Asked, not required, to keep it installed 6 weeks; paid for the test and the feedback either way.

**Counting installs.** Each participant gets their own dev Connect customer and link, so every install maps to one participant and one team id, with no names. Right after an install, Tod checks by hand on dev with that grant (no new product code), metadata only, never messages: the team id, the human member count (`users.list`), and #general's creation date (`conversations.info`). A workspace with fewer than 3 humans or created in the last 28 days is a throwaway: that participant is asked to return the study before the AI step (eligibility, not a penalty for leaving later). The count is Slack's own Installation Count (daily), re-read weekly against our team id list; only workspaces passing the metadata check are logged as real in `connect/submissions/slack.md`.

**Before launch.** Check Prolific's study rules on installing an integration in a participant's work account (not found on its public help pages); if it refuses, User Interviews' pay-as-you-go is next, at its price. 2026-11-29: allowed (third-party services are fine when the description says so). 2026-12-02: the workspace id counts as employer-identifying data, which needs Prolific's written approval; requested (ticket 215561259101365), launch waits on it. The privacy notice sent with the request is the study description's "Your data" section.

## Reading the funnel (2026-12-01)

Connect counts every step of every connect attempt in its own database
(`funnel_events`), so where testers drop off is read, not guessed. An attempt
is one connect session: `started` (the session was made), `sent_to_vendor`
(the link was opened and Connect sent them to Slack's authorize page; Slack's
page itself is out of sight), `returned` (Slack sent them back; `detail` is
Slack's error, e.g. `access_denied`), `installed` (grant stored, with Slack's
team id), `failed` (with why), `first_tool_call` (the first tools/call after
that install, with the tool). Ids only: no names, no message contents.

The operator reads it per step and per attempt, over a window of attempts by
start time (default the last 30 days), optionally one customer's:

```sh
GET /v1/operator/funnel?app_id=slack&from=2026-12-01&to=2026-12-15[&customer_id=<uuid>]
```

Each step gives attempts, distinct workspaces, and counts by detail; each
attempt gives its team id, its steps with timestamps, `last_step` (where it
stopped), and `connected_now` (its connection still exists and is active, the
"still installed a week later" check). Tod: `$TOD connectFunnel`.

The study rule reads straight off it: pass is 10 workspaces at
`first_tool_call` that are still `connected_now` a week on; under 8, the
`last_step` of the rest says whether they dropped at the link
(`started`), at Slack's screen (`sent_to_vendor`, or `failed` with
`access_denied`), or after installing (`installed`, no tool call).
