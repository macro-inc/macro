# teammate

## What it is

`@macro-inc/teammate`: everything an agent teammate does, as one versioned
package (`version` in `package.json`, semver). Its capabilities, their prompts,
the charter, the composer, the guards and the brain (Pi, `behavior/agent/pi/`). An agent's own
repository (rendered from `../starter-agent`) is who it is: `agent.json`,
`AGENT.md` (standing instructions), `config/`, its own `capabilities/`
(loaded by `behavior/context/own.ts`), its memory, and the `teammate`
version it was made for. The repository's `cli.ts` imports this package's.

## Start here

- `ARCHITECTURE.md`: layout and the rules the code keeps (no casts, IO only in
  `behavior/context`, paths only through config).
- `TESTING.md`: how to write capabilities and their tests (the `testing/` kit,
  conventions, what land checks).
- `PROMPTS.md`: every prompt each wake, call and side model gets, and the plan.
- `behavior/index.ts`: the whole behavior; `index.ts` builds the real context;
  `cli.ts` is `bin/agent` (`commands.ts` for everything run as the agent).
- `eval/`: `bin/agent eval`, the brain evaluation (Pi brain spec): 36 fixtures
  woken through each arm's real brain, charter, requests and guards, in a world
  of stand-in Macro capabilities. Each stand-in is checked against the real
  function with `mirror` (`eval/world/mirror.ts`), so a changed signature fails
  the typecheck: change the stand-in with it. Pi runs on the configured arm's
  model roles, using an existing teammate relay or `MUPPET_CREDENTIALS_FILE`.
  Browser tasks need `EVAL_CHROMIUM` or `chromium` on PATH. Results land in
  `results.md`.

## Prompts

Prompt prose is a `.md` file beside the code that fills it in (`fill` from
`behavior/prompt/fill.ts`: `{{name}}` placeholders; a missing or unused value
throws). The charter is `behavior/prompt/charter.ts`, in layers:
`charter({ principles, standing })` gives the packaged base under "From Macro,
who made you" (ending with `charter/base-wins.md`), then the repository's
`PRINCIPLES.md`, then its `AGENT.md` under "From your owner".
`charter/mention-tags.md` is a copy of `crates/prompt/src/mention_tags.md`,
since the runtime ships this package alone; `prompt/test/mention-tags.test.ts`
holds them equal, so change both together. Change wording in the file, never in a TypeScript
string; `behavior/prompt/test/prompts.test.ts` snapshots every prompt, so a
wording change is reviewed as its snapshot diff (`bun test --update-snapshots`).

## Boundaries

- Depends on: `@macro-inc/muppet` (runtime, `muppetApi` here ≤ its
  `apiLevel`), `@macro-inc/sdk`, `@macro-inc/observability`.
- Used by: every agent repository, through `node_modules/@macro-inc/teammate`,
  placed there by the agent's image (TypeScript source, no build).

## Checks

Run from this directory, after `bun install` at the root and `bun run build`
in `packages/sdk`:

- `bun run check` (typecheck and tests); `just check` for Biome.
- `bun run scenarios`: only `scenarios/` (full-wake scenarios built with the
  `testing/` kit), with a longer timeout; `bun run test` already includes them.
- `../starter-agent`: `bun run check` runs the repository against this package.

## Gotchas

- `capabilities/profile`: the agent changes its own face (`updateMyProfile`:
  a portrait drawn from `@macro-inc/agent-portrait` with sharp, or an image
  of its own squared to 256 px, stored with `macro.me.uploadProfilePicture`),
  name, role and call voice (`listVoices`, `sendVoiceSamples` to let someone
  hear a few as inline audio in a channel, `setVoice`) through
  `macro.me.updateAgentProfile` (`PATCH /team_agents/me`). `setVoice`
  resolves once Macro has committed `config/voice.json` to the repository's
  main, which the next call reads at join; on a call, `change_voice` leaves
  and rejoins at once to speak with it (`calls/DESIGN.md`). The voice is
  also the `voice` setting: `setMySetting({ key: 'voice' })` goes through
  `setVoice`.

- `capabilities/about`: `myUsage` is what the agent costs and has done:
  Macro's meter (`macro.me.agentUsage`, `GET /team_agents/me/costs`: today,
  the last 7 and 30 UTC days, and the part counted against the allowance),
  its own budget ledger's finished runs by kind of wake (the owner's days),
  its caps, whether it is paused for credits, and its jobs by status and how
  those that ended in each period ended (`usage.ts`; span `agent.about.usage`,
  counts only). The "What you are" section shows today's spend from the
  ledger and the last 30 days from the meter as last read: a read older than
  10 minutes is refreshed behind the wake, so no wake waits on it.

- The owner's time zone is Macro's, never `agent.json`'s
  (`context/owner-time-zone.ts`, `macro.me.ownerTimeZone()`, `GET
  /team_agents/me/owner_time_zone`: the owner's calendar settings default,
  else their primary calendar's). The agent's process learns it at start
  for the owner's day (`config.timeZone`, UTC while Macro knows none),
  keeping it in `state/run/owner-time-zone/zone` for scripts; every
  prompt's `<current_time>` reads it again (at most every 5 minutes,
  `agent/pi/time.ts`). The agent can't set it: while Macro knows none, the
  prompt has it ask its owner once and point them to Settings › Calendar ›
  Time zone. Migration 05 drops the old `timeZone` key; `Settings` still
  accepts it, ignored, like `model` and `thinking`.

- `capabilities/<area>/index.ts` re-exports `behavior/capabilities/<area>`:
  the path models guess for a capability (`@macro-inc/teammate/capabilities/chat`),
  named in the charter's "How you run". A new area gets its file there too
  (`test/capability-paths.test.ts` fails without it).

- A script's process (and the tool host) runs under bwrap (`hiding` in
  `behavior/context/startup.ts`): the enrollment's credentials hidden, the
  checkout and its `.git` mount points (they can't be moved aside), its
  `.git/config` and hooks read-only. So git there can't authenticate to the
  agent's remote: code that fetches or pushes uses `heartbeat.git`, which in
  a script sends `fetch`/`push` to the agent's process over the relay
  (`capabilities/heartbeat/remote.ts`, `/local/git/run`). That refuses any
  other command, remote or option, and any forced push or delete of `main`,
  and runs what it allows with the agent's own git (`agentGit` in
  `capabilities/heartbeat/repository.ts`), which trusts nothing a script can
  write: `gitCommand` pins every setting that names a program, and on a
  computer (`Startup.gitRemote`, from start-agent) the launcher's credential
  helper and remote URL, no proxy or resolve override, `GIT_COMMON_DIR`, no
  global config and only the remote's scheme; `guardRemote` refuses a fetch
  or push that `insteadOf` would send elsewhere, and `guardSubmodules` any
  `add` while a repository is staged inside the checkout (add would run git
  in it, with its own config). Run the agent's own git
  through `agentGit`, never `git` by hand. start-agent rewrites
  `.git/config` each boot, so a filter, diff or merge driver can only come
  from a config a script wrote past the sandbox.
- Anything in an agent's repository is read from `config.root` (the
  workspace), never beside this package: the package is read-only on a
  computer. `config/screen.json` is the example: the agent tunes it.
- Code-driven behavior an owner may want changed (a greeting, the typing
  indicator, how fast it types, a fixed DM) is a setting (on or off, or a
  whole number in bounds) in `behavior/capabilities/settings/registry.ts`
  (`config/behavior.json`), read where it acts with `readBehavior`, so the
  agent can list it (`mySettings`, its "What you are" section) and change it
  (`setMySetting`, which commits `config/behavior.json` alone, so a change
  never leaves the brain dirty for a migration) instead of only noting the
  instruction. The call voice is listed and changed the same way, as the
  `voice` key (`SettingKey` is `BehaviorSettingKey` plus `voice`), but stays
  in `config/voice.json`, changed through the profile's `setVoice`; never put
  it in `BehaviorSettings`.
- Raise `version` once per release, not per change: it is in the root
  `bun.lock`, so a bump also refreshes `nix-support/node_modules-hashes.json`.
  Raise `muppetApi` only after muppet's `apiLevel`.
- A change to files every existing brain has (`AGENT.md` wording, a config
  key, a state layout) is a brain migration in `.migrations/<NN>/` plus the
  same change in `../starter-agent`, not code here: see
  `docs/design/brain-migrations.md` and `.migrations/README.md`.
- The brain is Pi, in this process: `behavior/agent/pi/` (the adapter),
  `behavior/context/pi.ts` (runtime and sessions; nothing discovered, only the packaged skills, `behavior/agent/skills.ts`),
  `behavior/context/tool-host/` (`bash`/`read`/`write`/`edit` in a sandboxed
  child) and `behavior/context/sessions.ts` (the live session files, one
  writer each). Code asks for a model role, never a model
  (`behavior/agent/roles.ts`). See `ARCHITECTURE.md` for overrides, escalation,
  and eval arms. Voice calls have their own Pi session on the `call` role,
  copied scrubbed to `state/private/sessions/call/<month>/` at the end.
  Side questions use single model calls through `behavior/context/side.ts`.
  `offline.test.ts` needs
  `unshare` and `strace` and is skipped without them.
- The harness knows each wake, never from the model: every wake's model
  calls carry its wake id (Pi's request headers, `wakeHeader` in
  `context/wake-header.ts`), and every wake, however it ends, finishes
  (`spannedWakes` in `agent/wake.ts`, `finishWake` in `agent/billing.ts`)
  through `/brain/teammate/*` on the relay
  (`behavior/context/harness.ts`: one POST, answers read against the Rust
  route's type, every failure a value (a refusal with the harness's
  `message` as its `reason`), every call given up after
  `harnessTimeoutMs` so a hung harness never holds a wake or a script). What the agent costs is its model
  calls at API prices, metered by the harness. The work
  log (`capabilities/work-log`) is for people; a failed write is logged in
  the `work-log` stream and never fails the work, a failed finish in
  `wakes`. A note's `taskId` that names one of the agent's jobs stands for
  that job's Macro task (or none): a job's id is no Macro task. The local budget
  ledger (`budget.ts`) stays a safety cap on model spend.
- Out of AI credits: the brain gateway refuses a model call with a 403 whose
  message starts with the code `out_of_ai_credits:`. `budget.ts`
  `budgeted` reads the code from the wake's error (`refusal.ts`
  `refusalOf`, a typed `RefusalCode` from the provider body or the
  message's leading code, checked against
  `crates/brain_gateway/contract/refusals.json`), never the prose, and ends the wake with its own prefix
  (`creditsRefused`, outcome category `credits`), keeping the provider's
  error for logs and spans. The owner hears "I'm out of AI credits …" in
  their DM once a day (`state/run/budget/told-credits`, the instant they
  were told); a line that timed out counts as told, so a late send is never
  said twice.
- Paused (`agent/paused.ts`): a reply run that ended out of credits with
  nothing posted, whose conversation has a DM or mention from someone
  other than the owner, posts one fixed line ("I'm paused: my owner is out
  of AI credits. I'll pick this up once they add credits."), no model call
  (`events/handlers/paused.ts`), once per conversation each owner's day
  (`state/run/budget/paused-replies`, kept with its thread until credits
  are back). A job whose run ends out of credits pauses (digest status
  `paused`, `capabilities/jobs/digest.ts`, `later.ts` `hold`): it keeps its
  place, the run isn't one of its attempts, and nothing is said for it; if
  credits came back while it was being refused, it goes straight back in
  line.
- Job time: a run of a job with a Macro task (`macroTaskId`) is timed on
  that task as the teammate's own timer (`events/handlers/later.ts`
  `startTiming`/`stopTiming`, `JobTasks.startTimer`/`stopTimer`): started as
  the run starts, stopped and saved as it ends however it ends (done,
  failed, cancelled, paused for credits, waiting on a person). The teammate has one
  timer, so of runs at once the newest is timed and the next one resumes
  when it ends. A boot stops a timer a cut-off run left running (one past
  Macro's 8-hour limit is discarded). Never the model's to start or stop;
  outcomes on the run span (`agent.job.timer`, `agent.job.timer_stop`).
- Cancelling a job (`capabilities/later/cancel.ts`, `cancelJob`): only the
  agent's process cancels, since only it holds the running wakes' stops
  (`WakeStops` in `agent/wake.ts`, on the steer ports: the Pi brain
  registers each wake's stop, then checks whether its job was called off
  before that); every other process forwards over the relay
  (`/local/jobs/cancel`). Muppet's wake has no cancelled kind (and changing
  muppet's API needs a teammate major), so a stopped wake ends `failed`
  with `cancelledError`, which the failure telemetry and spans skip; the
  runner never reads it, and settles the job from the `cancel` on its
  digest. A job's own wake cancelling itself is answered `stopping` at
  once: waiting would wait on itself. See `capabilities/steer/DESIGN.md`.
- Credits back (`agent/restored.ts`, `events/handlers/restored.ts`): the
  harness closes the pause when the payer can spend again and wakes the
  computer; the agent reads `usage.restored {reason, remaining}` from
  `POST /brain/teammate/usage-restored` after its cursor
  (`state/run/budget/restored-cursor`), at boot, at once after a full page
  (100), and each minute while the owner's told marker, a paused job, a
  told conversation or an unfinished event is held (a replayable source).
  Its handler requeues every paused job, says "I'm back …" once per
  conversation per pause (in its thread), tells the owner why if they were
  told credits ran out before it came back, and only then moves the
  cursor. Delivery is at least once: whatever failed is tried at the next
  read, and a retry may repeat a line that already went out. A reason it
  doesn't know is malformed and logged, never guessed.
- Secrets are masked only by `behavior/redaction` (`maskSecrets`, with
  `known` for values the teammate holds): `crates/secret_masking`'s
  algorithm over a copy of its `shapes.json`, which
  `redaction/test/redaction.test.ts` holds equal and runs the crate's
  `fixtures.json` against. Change the table in the crate, then copy it.
- Its third-party packages are locked by `bun.lock` here
  (`tooling/scripts/starter-agent-lock.sh`), which the image installs from.
