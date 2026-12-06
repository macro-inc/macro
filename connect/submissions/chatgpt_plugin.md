---
vendor: chatgpt_plugin
apps: []
state: approved
portal: https://platform.openai.com/plugins
account: connect@macro.com
submitted: 2026-11-13
last_contact: 2026-12-04
next_action: "Published 1.0.1 on 2026-12-04, listed publicly. Watch the plugin page and OpenAI mail for reviewer notes or delisting; the next version moves the person-token disclosure out of the listing's top paragraph, riding with the next real update"
next_action_owner: agent
due: 2026-12-19
---

Macro's own ChatGPT plugin, not a Connect OAuth app. It is here so the tracker
shows it. The working record stays in the ops repo, `state/memory/shared/chatgpt-plugin.md`;
the package is in Macro's repo, `services/mcp-chatgpt-worker/plugin/`. Task:
<https://macro.com/app/task/01a1a4aa-cf89-7add-9eb2-5fa30f3ea57c>

## Log

- 2026-11-09: retested on prod (Macro v2026.11.6.1). Ran: `/.well-known/openai-apps-challenge`
  200 text/plain, the token in Doppler `agent-harness-service/prd`; a DCR client with
  chatgpt.com's redirect gets the chooser (Google, email, password); in ChatGPT (connect@,
  free plan) "Connect another account" -> chooser -> email code as Tod Probe -> connected;
  ChatGPT's app view lists 160 tools (92 write, 68 read), no ExecuteCode, DescribeCodeTools,
  ReadCodeDocs, or the six #9513 hides; "list my 5 most recent Macro items" returned 5 real
  items. Same user through a claude.ai-redirect client gets only the 3 code-mode tools, so the
  ChatGPT exception is what's working. Didn't run: password login past FusionAuth's form (no
  test password exists), portal upload, domain verify, tool scan. claude.ai clients now get
  the chooser too (Macro's email sign-in change), so the pending macro#9625 looks moot.
- 2026-11-13 16:08Z: SUBMITTED for review from Macro's OpenAI org, plugin
  plugin_asdk_app_6af636646e308191a8730929cd7dece8, version 1.0.0: the package from
  macro-inc/macro#10570 (black-and-white logo), MCP
  https://mcp-chatgpt-worker.macroverse.workers.dev/mcp, domain verified, demo video
  https://youtu.be/UegUim6f9cw. Reviewers sign in by email code as
  mcp-review at theaicompany.org (OpenAI's review inbox; the account was created first and holds
  Macro's starter docs), so no password account was needed. The tool scan's non-blocking
  findings (destructive/open-world hints, a few unclear names) went in with a note.
- 2026-11-16 17:10Z: REJECTED. OpenAI's review mail (connect@, from openai-review at tm.openai.com):
  "A plugin call returns personal identifiers that isn't required for the user's request." It
  offers an appeal by reply. Portal (Plugins, as connect@ in Macro's org): version 1.0.0
  "Changes required", MCPs "Needs attention", Findings on 39 tools, none marked Blocking:
  destructiveHint false on writes (19), "needs further review" on new tools (14), openWorldHint
  false (9), unclear names (8), promotional names (4), descriptions claiming more than they do
  (4), one comparing itself with alternatives (calendar_write), one bundling unexposed
  operations (ai_write). No appeal sent: the finding is plausible (entity tools return whole
  records). Due 2026-11-17 to start the fix.
- 2026-11-18 ~01:20Z: Sweep, no change. Dashboard as connect@: Publication "Not published", Metadata & skills 1.0.0 "Changes required", MCPs "Needs attention", get-started skill "Checks passed". No OpenAI review mail since the 11-16 rejection. Still waiting on macro PR https://github.com/macro-inc/macro/pull/10890 (Eric merges) before a new version goes in. Due unchanged.
- 2026-11-18 06:45Z: macro-inc/macro#10890 (person tokens, with #10944's names/docs) merged 00:41Z. Every Deploy on Push since fails one job, Deploy MCP ChatGPT Worker (dev): "Missing PERSON_TOKEN_KEY in dev"; the check is right, the Worker won't boot without it, so #11090 closed as moot. Prod Worker last deployed 11-12, old code. Connect's Cloudflare token can't reach Macro's account. Waiting on Eric for the secret in dev and prod plus a prod deploy; then resubmit.
- 2026-11-19: Sweep, no change seen. The platform dashboard rendered blank in the automated browser (fresh tab, reload, ~3 min through Cloudflare: page loads, empty body), so its state wasn't read. No OpenAI mail since the 11-16 rejection (mail log, filtered mail). Dev Worker has PERSON_TOKEN_KEY (11-18); prod secret and prod Worker deploy still wait on Eric (asks.md). Due 2026-11-21.
- 2026-11-19 ~23:42Z: PERSON_TOKEN_KEY set on the prod ChatGPT Worker and the Worker deployed (release v2026.11.19.0 green). ChatGPT check on prod passed (search, owner by name, create, delete with confirm). Portal rescan: 17 non-blocking findings, 0 blocking. Version 1.0.1 uploaded and submitted; OpenAI's "Submission Received" mail came 23:45Z.
- 2026-11-20: Sweep, moved. Dashboard as connect@ (fresh load): version 1.0.1 "In review", estimated review completion Nov 23, 2026; publication "Not published"; MCP "Configured". No OpenAI mail since the 11-19 receipt (mail log, filtered mail). Waiting is mine now, not Eric's: due 2026-11-21 -> 2026-11-23.
- 2026-11-21: Sweep, moved. OpenAI mailed connect@ at 03:08Z that the plugin was approved; the dashboard as connect@ confirms it: Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured" (a first load showed MCP URL "Endpoint unavailable"; a reload cleared it, and https://mcp-server.macro.com/mcp answers 401 with its resource metadata as it should). MCPs still "Needs attention" for the same non-blocking tool findings. Not published: going public is Eric's call, asked 03:10Z. State approved; owner human; due 2026-11-28 to ask again.
- 2026-11-22: Sweep, no change. Dashboard as connect@: Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured", MCPs "Needs attention" as before. No OpenAI mail since the 11-21 approval. Not published: still Eric's go. Due stays 2026-11-28.
- 2026-11-26: Sweep, no change. Plugin page as connect@: Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured" (the plugins list shows MCP "Unavailable" across reloads, the plugin page does not; https://mcp-server.macro.com/mcp answers 401 with its resource metadata). Not published: still Eric's go. Due stays 2026-11-28.
- 2026-11-27: Sweep, no change. Plugin page as connect@: Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured", MCPs "Needs attention" as before; https://mcp-server.macro.com/mcp answers 401. No OpenAI mail. Not published: still Eric's go. Due stays 2026-11-28.
- 2026-11-28: Sweep, no change. Plugin page as connect@: Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured", MCPs "Needs attention" as before; https://mcp-server.macro.com/mcp answers 401. No OpenAI mail. Not published: still Eric's go, asked once 11-21 and still in his asks; not re-asked (one ask, no nagging). Due moved 2026-11-28 -> 2026-12-05.
- 2026-11-29: Sweep, no change. Plugin page as connect@ (the old tab hung again; reopened fresh): Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured", MCPs "Needs attention" as before; https://mcp-server.macro.com/mcp answers 401. No OpenAI mail. Not published: still Eric's go, already in his asks; not re-asked. Due stays 2026-12-05.
- 2026-11-30: Sweep, no change. Plugin page as connect@ (fresh tab): Metadata & skills 1.0.1 "Approved", review status "Ready to publish", publication "Not published", MCP "Configured", MCPs "Needs attention" as before; https://mcp-server.macro.com/mcp answers 401. No OpenAI mail. Not published: still Eric's go, already in his asks; not re-asked. Due stays 2026-12-05.
- 2026-12-04 ~00:25Z: Published on Eric's go: 1.0.1, listed publicly in ChatGPT's directory (https://chatgpt.com/plugins/plugin_asdk_app_6af636646e308191a8730929cd7dece8). Announced in Macro Internal. Next version moves the person-token disclosure out of the listing's top paragraph (a Macro engineer, 12-04), riding with the next real update.
- 2026-12-05: Portal checked, no change. platform.openai.com/plugins as connect@: Macro 1.0.1 published, MCP "Configured"; the old 1.0.0 draft still sits beside it, not submitted. No OpenAI mail but marketing. Due moved 2026-12-05 -> 2026-12-19.
