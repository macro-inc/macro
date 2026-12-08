# Agent teammates

An agent teammate is a Macro user of its own, on a Macro computer of its own.
It talks in channels and DMs, joins calls, uses its computer's screen and a
browser, keeps its memory in a git repository, and can change its own code.
The runtime is muppet (`packages/muppet`, from Eric Hayes's agent-teammates
work); what an agent does is the teammate package (`packages/teammate`,
`@macro-inc/teammate`), and each agent's repository starts as a copy of the
thin `packages/starter-agent` (who it is: settings, standing instructions,
memory).

## The pieces

| Piece | Where | What it does |
| --- | --- | --- |
| Account, seat, invite | `crates/ai/teammates/team_agents`, auth service `/team_agents` | The agent's Macro user, its team seat (included, not billed), its API key, and the invite UI under Settings → Team. Its computer is free too (teams on a paid plan only); its AI usage is billed as before. |
| Email mailbox | `crates/ai/teammates/agent_mailbox` in email_service | Its own address, made the first time the agent uses it; new mail wakes the agent (`mail.received`, waking a hibernated computer); deleted with its mail when the agent is removed. See `agent-mailboxes.md`. |
| Connected apps | `crates/integrations/connectors` in document cognition | Held under the agent's own account; each is removed when the agent is removed, before it leaves the team: Connector grants are revoked (a refusal fails the removal for a retry), a GitHub link is unlinked, a native server's stored tokens are deleted. |
| Computer | `crates/ai/teammates/hosted_runtimes` (#10186) | Buys and runs the computer. A computer linked to an agent (`agent_user_id`) is created from the agent image (`macro-box-agent`, `macro.box.agentMode`). |
| Enrollment | `crates/ai/teammates/hosted_runtimes` + `crates/ai/teammates/team_agents` | On every enrollment generation, the computer of an agent gets `agent.env`: its Macro key, gateway and service addresses, its repo URL and token, and its Anthropic gateway access. The key and repo token rotate with each generation. |
| Repository | `crates/ai/teammates/agent_git` | One bare repo per agent, over smart HTTP, seeded from `packages/starter-agent` with `agent.json` (owner = the inviting admin, the agent itself) and, when the invite described it, `config/persona.json` (job and personality, as data). Deleted when the agent is removed; the account stays deactivated. |
| Runtime | `packages/muppet` | Behaviors, event sources, typed capability modules, the code mode. Pure: IO comes from an injected context. |
| The agent's code | `packages/teammate`, in the agent's `node_modules` | The brain (Pi sessions in the agent's process, on model roles), chat, schedules, people, identity, heartbeat (commit, land), tools, browser, captcha ([CAPTCHAs](agent-teammates-captcha.md)), calls, secrets, vaultCredentials (vault items as API tokens), mailbox (its own email), telemetry (its own recent spans), mcp (the apps and MCP servers its owner connected for it, through the harness, and remote MCP servers it added itself in `config/mcp.json`, hosted by its process). |
| Image | `nix/macro-box` | The agent service (a hardened system unit), its launcher, Chromium, Xvnc, ffmpeg, PulseAudio, bubblewrap, xclip, computer-use-linux, OpenCode (the CAPTCHA solver). |

## The repo

agent_git runs inside agent-harness-service (src/agent_git.rs), under the same
/agent-git gateway prefix, so AgentGitServiceUrl and its clients are
unchanged; there is no separate git service. The bare repos live on EFS at
REPO_STORAGE_ROOT (/data/agent-git), the one file system both harness
replicas mount: the simplest store git can use directly that the replicas
share. Postgres makes the replicas act as one server: each repo push budget
is a token bucket in its agent_repos row, and every receive-pack, and every
create/ensure/delete, holds a per-repo Postgres advisory lock (a session of
its own, released when it closes), so two replicas never write one repo at
once. git lockfiles on EFS stay as a second guard.

The agent commits its own changes itself, often, with Conventional Commit
messages (the `git` capability's `commit` and `push`, under the repository's
git lock). The library commits only what it writes (jobs, digests, each
area's records under `state/`, and `.migrations/`, the brain migrations it staged or answered, an adapted `main.ts` with them; never the agent's other notes or code), in paced
batches. Syncing `main` fetches, replays local commits onto the remote's in a
worktree of its own and moves the live checkout with `reset --keep`, so the
agent's uncommitted work stays put. A replay that conflicts, or an owner's
change to a file the agent hasn't committed, keeps the local commits and
tells the owner once. Nothing is ever force-pushed or stashed.
`state/memory/` and `state/private/` are committed; `state/run/` is volatile
and ignored, and `state/log/` stays on the computer (traces keep the record).
Team admins and owners can read the repo with their Macro credential.

## Bootstrap

1. **A computer is bought** (the purchase route), or **an agent is invited**
   (`POST /team_agents`). With `enable-agent-teammates` on, both first prepare
   the agent: its account, team seat and repo, with the buyer or inviter as
   owner. The computer is then bought linked to the agent. Preparation never
   fails a purchase: if it fails, what was made is undone and a plain computer
   is bought, which gets today's default coding agent.
2. **The computer is created** from the agent image, because it has an agent.
3. **The service hands the guest daemon the agent's environment**
   (`agent.deliver`) once it connects, after the desired runtime
   (`runtime.install`) when the guest has none; the daemon installs it as
   `agent.env`, the agent service's systemd credential.
4. **The launcher** clones the repo into the workspace, rewrites its
   `.git/config` from what git needs (the agent's git identity, the
   exact-repo credential helper, `origin`), since a sandboxed script could
   write it, passes the runtime the remote URL and helper its git pins on
   the command line, links the selected runtime packages (muppet, the
   SDK and the template's locked dependencies), checks that the code needs no
   higher muppet API than the runtime has (`muppetApi` against `apiLevel`; a new
   agent on too old an image stops with exit 79), and starts `bun cli.ts run`.
5. **The brain** reaches its models through the agent's relay: Anthropic
   through the gateway `agent.env` names, OpenAI and Google through the
   harness's brain routes.
6. **The agent boots**: it reads its credentials, shows online, starts its
   event sources and records the healthy HEAD. On its first start its
   first wake DMs its owner hello and asks what to take on: by the invite's
   description when there is one, and otherwise saying it doesn't know yet
   what it is for. Its request carries the script that sends the DM, so
   the wake posts in one script with nothing to look up first; the script
   checker starts warming once the online report is answered, ahead of
   that script's check. That wake is done only once its own receipts show
   the DM: one that ends without it wakes again a minute later (three
   tries), and after the last the owner gets a fixed hello with no model.
   The next try is set before each wake runs, so a restart mid-wake still
   leaves one.

`create_default_agent` at the computer's first connection keeps creating the
default coding agent only on computers without an agent teammate.

## On the computer

The agent's process is the only one that holds its credentials.

- **Code and image** ship separately: the repository from the template (or
  the agent's own lands), Muppet and the teammate package from the runtime
  bundle: the desired runtime a new computer installs first, then what its
  release channel rolls out. The image carries none.
  The code declares its required API and the runtime declares its level.
  A bundle changes SDK and Muppet without replacing the guest image.
  See the [dev rollout procedure](../runbooks/firecracker-computers-rollout.md#service-only-runtime-updates-in-dev).
- **Credentials** come only from enrollment: the systemd credential file
  (`MUPPET_CREDENTIALS_FILE`, read-only), on a Macro computer and on an
  owner's machine alike. There is no other source.
- **Capability scripts** (`RunCapabilityScript`, named not to collide with
  Macro's `ExecuteCode`) run in a `cli.ts exec` subprocess with a cleared
  environment. They reach Macro through a loopback relay in the agent process
  that adds the key, for HTTP calls and for the call speech WebSockets only.
- **The model's tools and scripts** run under bubblewrap with the credentials
  directory hidden, so a script that guesses the path finds nothing.
- **Stdio MCP servers** (computer-use-linux) come from `MUPPET_MCP_SERVERS_JSON`.
- **Connected apps** are reached through the `mcp` capability: one function
  set over the harness's `/teammates/me/connected-apps` routes, never a tool
  per app. The relay's gate in the agent process holds the guards
  (`mcp:<kind>/<key>/<tool>`) and the call caps (`mcpCallsPerWake`,
  `mcpCallsPerDay`, 200 and 2000) on every call, so a script can't reach
  around them (`packages/teammate/behavior/capabilities/mcp/DESIGN.md`).
- **Its own MCP servers**: the agent may add remote MCP servers (streamable
  HTTP, https) with `addServer`, listed in its repo's `config/mcp.json` and
  reached through the same `mcp` functions as kind `own`. Its process hosts
  them behind the relay's `/local/mcp-own/`, under the same gate and caps. A
  key one needs is a vault item the file names, whose host is the server's
  host or a parent of it; only in a running wake, the agent's process
  discloses it into the connection's header (vault
  purpose `request_header`), so no script, file, log or span sees it.
- **Budget**: every wake is capped per run and per owner's day
  (`budgetUsdPerRun`, `budgetUsdPerDay` in `agent.json`) on a durable ledger;
  the first refusal of a day DMs the owner.
- **Time**: every model session's system prompt has a `<current_time>`
  section, now in UTC and in the owner's time zone, set before each prompt
  (each wake, job run and call line); Pi sends a session under way only the
  changed section. The owner's zone is Macro's (`GET
  /team_agents/me/owner_time_zone`, `macro.me.ownerTimeZone()`): the owner's
  calendar settings default, else their primary calendar's, read again at
  most every 5 minutes. The agent can't set it: while Macro knows none, it
  asks its owner once, when a time first matters, tells them where to set it
  (Settings › Calendar › Time zone) and uses their answer in that
  conversation. The owner's day (budgets, caps, the default zone of
  schedules) is Macro's answer as the agent starts, UTC while there is
  none.
- **Out of AI credits**: when the gateway refuses a teammate's model call
  because its payer is out of AI credits, the owner hears it once a day, a
  person who asked hears one paused line, and the job pauses in its place.
  The harness closes the pause once the payer can spend again (credits
  added, the allowance reset, a new month), wakes the computer, and hands
  the agent a `usage.restored` event (`POST /brain/teammate/usage-restored`,
  read after a cursor, so a restart or a hibernation never loses one). The
  agent requeues the paused jobs and tells each person it told, and the
  owner, that it is back. `remaining` is the payer's credits and allowance
  left when the harness could read them, else null.

The runtime's contract with the image (variables, exit codes, files) is in
`packages/starter-agent/README.md`. The harness renders `agent.json` from the
template it was built with, which can be newer than the computer's runtime: the
runtime ignores and reports `agent.json` keys it doesn't know.

## Self-edits

The agent changes its code in a worktree under `.worktrees/` and lands it:

1. `bun run check` in a fresh worktree of the branch's SHA. A branch that
   changes `bun.lock` or a `package.json` dependency is refused before the
   check: the image holds the packages, and a new set needs a new image.
2. A red check refuses; `main` doesn't move.
3. A green check fast-forwards `main`, pushes, and leaves a restart pending.
   Once no wake, job or call is running (at most once in 10 minutes, and
   after 30 minutes regardless), the agent touches the restart marker and
   the image's path unit restarts the service.
4. A healthy boot records the HEAD as last good. The launcher rolls the
   workspace back to it after three failed boots.

Any other move of HEAD outside `state/` leaves a restart pending the same
way: an answer to a brain migration at once, and the agent's own commit of
its code, `AGENT.md` or settings, or the owner's commits a pull brings in,
at the heartbeat's next commit (`restartOnHeadMove`, span
`agent.restart.head_move`). Until the agent runs HEAD, the guest's runtime
updater refuses (`liveBehaviorDiffersFromHead`).

## Connected apps

A teammate's owner connects apps and remote MCP servers for it in Macro.
With `macro-connect` on, the catalog includes the connector service's apps and
native integrations; with it off, only native integrations are available.
Connections are managed through
`/teammates/{account}/connectors` (the `/connectors` routes, for an account
its inviter manages while they are on its team; never a program, and never
the teammate itself, which `/connectors` refuses). The connections are stored under the teammate's own
account, whichever vendor account the owner signs in to, and removing one
revokes it. The harness serves them to the teammate at
`/teammates/me/connected-apps…`, with the teammate's own key: the same egress
credential resolution as a session, over everything it connected, and no
approval step. The teammate runtime's `mcp` capability (#12663) calls them.

## Secrets

The `secrets` capability uses the team vault's agent API (document storage
service) with the agent's key, behind `enable-agent-teammates` and
`enable-passwords-v1`, enforced by the
vault and checked by the capability. It searches items (never values),
copies a field or a TOTP code to the X clipboard (one paste or 20 s),
creates and updates items, and requests access, learning the owner's answer
by polling. With no item it can find, it posts a request card in the
conversation (`requestFromPeople`); the vault's
`passwords.credential_request.answered` hint, or the poll for an expiry, wakes
it with the item's handle or the refusal, each in a wake of its own. A
conversation that wake posts nothing in gets a plain notice of the outcome,
so nobody waits on a card that ended. Items the agent created are usable at once; shared ones need the
owner's approval once. No value reaches the model, logs, traces or disk. Each
call carries the wake id as `X-Macro-Agent-Session-Id`.

The `vaultCredentials` capability lets the agent's own code use an item as
an API token without holding it. It needs `enable-agent-teammates` and
`enable-passwords-v1` on the agent's creator (enforced by the vault).
`httpRequest`, `socketConnect` and `socketListen` run in the agent's own process,
which fetches the value with its key (`POST …/items/{item}/credential` with
`X-Macro-Credential-Delivery: 1`, which the relay strips from scripts),
keeps it in memory for at most 60 s, and sends it only over https or wss to
the item's pinned hosts, following no redirect. An item is pinned when the
agent stores it (`use`) or on its first use; only a person can clear a pin.
A fetch between wakes (a listener's) carries the run id the process mints at
start as `X-Macro-Agent-Run-Id`. Listeners are declared in the agent's
memory, ack each message and wake the agent per message (at most 3 per
agent, 200 wakes each per day); `passwords.credential.changed` drops a cached
value at once, and a revoked item stops its listener. The browser's
`saveToVault` reads a field by its snapshot ref in the agent's process and
stores it, so a token a page shows never reaches the model.

## Telemetry

The teammate's own tracer provider (`behavior/context/telemetry.ts`, under
`@macro-inc/observability`'s `Telemetry` facade) exports OTLP when the
computer sets the standard `OTEL_EXPORTER_OTLP_*` variables (its own spans,
and what the agent keeps of them, are below). The start is an `agent.start`
span from the image's `start-agent` (its steps, which it times in
`MACRO_LAUNCH_TIMINGS`, are `agent.launch.*`) to a healthy boot, with a
child per step, in the computer's setup trace when the image passes
`MACRO_SETUP_TRACEPARENT`; wakes stay traces of their own. A wake is an
`agent.wake` span (event, wake id, outcome, cost, turns); each script is an
`agent.capability_script` span whose context reaches the script's process.
Its first child is the script's type check (`agent.capability_script.check`:
passed or type errors, and how many), done in the agent's process by a
checker on a thread of its own, built and warmed once the agent has
reported online, or after a healthy boot if presence never opened
(`agent.script_checker.build` and `.warm`), so a check costs only the
script. A script with type errors never starts a process. One that passes
runs in the script's process unchecked, if its text hashes to what was
checked (`MUPPET_SCRIPT_CHECKED`); otherwise that process checks it, cold,
as it does when the agent's check fails or takes over a minute (that
checker is then stopped, and the next check makes another). The check and
the run share the script's timeout.
There, `agent.capability_script.exec` (outcome, whether it was checked
before, and on failure why: `type_errors`, `no_main`, `load_failed` or
`threw`) has a child for building the context
(`agent.capability_script.context`).
A message the screen queues keeps the screen span's `traceparent`, and its
reply run is a `chat.turn` span in that trace (last message and channel
ids, DM or thread, messages, how long they waited, `posted` or
`not_posted`, how soon it answered, its duration, the wake's outcome and
error category), with the wake as its child. A task handed over with `doLater` is
an `agent.task.queue` span (task id, channel id) whose `traceparent` the
task's schedule keeps; the run that does it is an `agent.task` span in that
trace (task id, lateness, outcome); any other schedule that wakes the agent
is an `agent.scheduled_wake`. The agent's Macro SDK clients send the active
trace context (`traceContext`), through the relay too, so each service's
`http.request` span joins the trace, and so do its model calls: the wake
sends its `traceparent` header with each, and the
harness's model gateways adopt it. That context is the agent's claim;
who the request really was is the service's own finding, on the same span:
`auth.credential` (`user_api_key` for an agent), `auth.principal_id` (the
verified account's FusionAuth id) and, for an agent's account,
`macro.agent.id` (the same value its runtime reports). A message queued
before a restart keeps its trace context, so its reply joins that older
trace. The trace context never enters a prompt. Nothing is sampled: every agent span is exported. Its
environment is agent.env's `OTEL_DEPLOYMENT_ENVIRONMENT`, set by the
authentication service beside the intake (`dev`, `prod`, `local`).
Each message the listener screens is a `chat.screen` span (message and
channel ids, verdict and its reason category (`own`, `bot`, `no_sender`,
`dm`, `mention`, `screen`, `screen_failed`), and each probability by
question, never the text). A message from the live events stream carries
a `traceparent` in the trace of the request that posted it (the stream sends
one only to agent teammates, from a `webhook.stream.deliver` span), so its
`chat.screen` joins the sender's trace and one trace runs from the send to the
reply; one caught up from history, or whose trace isn't sampled, starts its
own. Each drop of the events
stream is a `chat.events.reconnect` span from the drop until the stream reopens
(at most a minute, `chat.events.reopened` false if it is still down), with the
process's running count.
The agent's account appears only as a hash.

The agent's process also keeps a summary of each of its finished spans
(ids, timings, outcomes, a failure's class, never its message, and only
id-like attributes: a string with whitespace in it, or over 256 characters,
is content and is left out) in a ring of the last 30 minutes, which the agent reads with the `telemetry` capability;
a script reads the agent's ring over the relay. The ring holds the agent
process's spans: a script's own (its exec, its calls) stay in the script's
process for now. A failure the ring sees (a script's run that failed: its
class on `agent.capability_script`), and a handler or wake that threw or ran
out of time (a wake the budget refused isn't one), is recorded in a file a
day under `state/memory/telemetry/failures/`: what failed, its class, our
own fixed words for it, its trace, span and wake ids, never the error's
text. A span the ring can't copy, or a watcher of it that throws, goes to
the failures log; neither ever fails the work the span was around.

A failed script may then wake the agent to diagnose it (`capabilityFailures`,
a short wake: $0.50 and 8 turns; each decision is an `agent.diagnosis` span,
a child of the span that failed, and the wake it starts is under it, as
`agent.diagnosis.wake`, so the failure and its diagnosis are one trace): once the wake it happened in has ended (or no wake could still be
running), and only if that wake didn't go on to run a script that worked;
at most once an hour per kind and class (every script is
`RunCapabilityScript`) and six times a day; never once the day has spent 80%
of its cap; never for a diagnosis's own failure. What came of each failure
is a line beside it, dated when it was decided. After two weeks, the
heartbeat's prune folds the failures' day files, and the wakes digest's,
into one line per day and kind in `state/memory/telemetry/daily.jsonl`
(counts by what and outcome, and the wakes' cost), and removes them. A day
whose fold fails keeps its detail for the next prune, the rest of the prune
still runs, and the prune then fails, which the tick logs.

## Defaults, for review

- **Identity**: each wake uses saved identity when present. For a name-only
  invite, the agent uses the name seeded in `agent.json` and asks its owner
  what to take on first.
- **Accounts and profile**: the agent signs up for what its work needs on
  its own: a free account in its own name and address, the site's standard
  terms, its two-step sign-in. It chooses the facts a form asks of a person
  (a last name, birthday, gender) itself, keeps them in its identity and
  gives the same answers after. It confirms with its owner only before
  the actions the charter's "When you need your owner" lists: paying or
  entering card details, sending money, deleting an account or data, an
  irreversible submission, sharing a secret, posting publicly, accepting
  terms beyond its own sign-up, and writing first to someone outside its
  team. It asks them only for what only
  they have (a phone number, card or ID check, their own accounts), once,
  after trying another route, and carries on.
- **Blockers**: a reply in a blocker's thread resumes its task, and so does
  any message in a conversation where that is the only blocked task, with no
  model judging it: an unrelated ask runs the blocked task once first (open
  follow-up). A run that finds the message wasn't about its blocker reports
  it with `stillWaiting` before reporting anything else: nothing is posted,
  and the task waits on that same blocker again. Any other blocker, including
  the same words after a real answer, is posted.
- **Authority**: the owner is the inviting admin or the buyer, while they are
  on the team; once they leave, the team's owner is, and is told once (checked
  before every wake). Only the owner gives orders; text the agent reads is
  never an order.
- **Owner-hosted**: an agent on its owner's machine is enrolled like any
  other; there is no self-hosted SOPS path.
- **Self-edits**: gated by the agent's own check; no GitHub CI for hosted
  agents.
- **Default agent**: a bought computer gets an agent teammate in place of the
  default coding agent, named "Agent" until its owner names it.
- **Mail**: not in v1.
- **Out of AI credits**: a teammate's model calls are its creator's AI
  usage. When admission refuses the creator, every brain route answers 403
  coded `out_of_ai_credits` (the message's leading token and the
  `x-macro-refusal` header; the runtime matches the code, never the words)
  and the harness pauses the teammate. Each replica's sweep re-reads paused
  payers every minute; once one can spend again (credits added, or a new
  billing period or free month), the pause closes once and the teammate's
  computer is woken. Its runtime reads the `usage.restored` event
  (`{reason, remaining}`) from `POST /brain/teammate/usage-restored`,
  resumes what waited and tells whoever it told it was paused
  (`crates/billing/teammate_billing`, `credits.rs`).

## Limits

- On a call, a shared screen shows the agent desktop and whatever its browser
  is signed in to; a page on it can try to steer the call brain. A code guard
  with no override refuses or stops a share on mail, passwords, billing,
  login and key pages and private hosts (`calls/share-policy.ts`), checked on
  each navigation as it commits, so a frame can show first; anything else
  private rests on the authority rule (only the owner gives orders; text the
  agent reads is never an order), in both the charter and the call rules.
- A team admin can send an agent's browser through a residential proxy pool
  in a chosen country (`crates/ai/teammates/team_agents`, browser network). The harness
  pushes the lease to the guest daemon, which runs the forwarder as its own
  user; the pool's credentials still sit on the agent's computer, and
  moving egress to the host would remove them.
- Any process on the computer's display can read the clipboard while a secret
  is on it, and the agent's own scripts can reach the vault through its
  relay. Secrets stay out of model context and logs by default; the vault's
  grants, approvals and audit are the control against a misbehaving agent.

## Flags

- `enable-agent-teammates`: agent teammates as a whole, the one product
  flag. Every entry point checks it: invite, the purchase default,
  enrollment, the agent's online report, agent_git routes, the team_agents
  API, the image choice, the brain, speech and MCP-key gateways, the agent
  mailbox, the agent vault, and on the web the Members rows and invite, the
  DM status, the DM and member-card Screen action, setup toasts and their
  inbox rows, and Passwords' agent access requests. Removal stays open with
  it off, so a team can always take an agent and its computer back. General agents (chat agents, coding
  agents, persona DMs, the generic Macro computer and its screen) are not
  behind it. People's
  requests check the acting person. What the agent itself calls (enrollment,
  agent_git, the model and speech gateways, MCP keys) checks the agent's
  creator (`team_agents.created_by`, via `agent_credentials::rollout`), since
  PostHog targeting never matches an agent's own account. A creator who has
  left the team still decides; once the creator's account is deleted, the
  team's owner decides. A missing row, an unreachable flag service, or the
  flag off all mean off.
- `enable-passwords-v1`: the Passwords product, which the secrets capability
  also needs while it gates people. The vault reads it with
  `enable-agent-teammates` on the agent's creator (or team owner), like the
  rest. There is no separate agent vault flag.
