# starter-agent

A new agent, ready to become someone's: an agent with its own Macro account
that talks with you in chat, joins calls with its voice, shares its screen,
keeps its own memory, and can change its own code.

Each wake uses the agent's saved identity (`state/memory/identity/identity.md`)
when present. With a name-only invite, the agent already knows its name from
`agent.json` and DMs its owner to ask what to take on first.

- What it does is the teammate package (`@macro-inc/teammate`, in
  `node_modules`): its capabilities, prompts and charter, with their own
  `ARCHITECTURE.md` and `ENGINEERING.md`.
- `AGENT.md` is its owner's standing instructions, inside that charter. It
  says nothing about who it is.
- `AGENTS.md` (and its `CLAUDE.md` link) is where a coding agent working on
  this repository starts.
- This file is how one is made and run.

## How one is made

Inviting an agent teammate in Macro makes its account, buys it a computer and
creates this repository for it on Macro's agent git server, rendered from
`packages/starter-agent` in the Macro monorepo: `agent.json` names its owner
(the admin who invited it) and itself, with every other key of
`agent.example.json`. The harness builds that template in, so it can be newer
than the runtime on the computer's image: a key the runtime doesn't know is
ignored and reported (a warning, `settings.unknown_keys` on the start span,
and a line in the heartbeat), never a reason not to start. Runtimes before
that refused such a key, so a new example key also waits for every
environment's image to carry a runtime that reads or ignores it.

The computer's image clones the repository, provides `@macro-inc/teammate`,
`@macro-inc/muppet`, `@macro-inc/sdk` and the programs the capabilities use,
and runs `bin/agent run` as a system service.

When it needs to learn its role, it DMs you in Macro. That conversation is
how it learns its purpose and how to talk. It writes what you tell it to
`state/memory/identity/identity.md`.

## What it can do

| Area        | What                                                                    | Needs, beyond its Macro key         |
| ----------- | ----------------------------------------------------------------------- | ----------------------------------- |
| `chat`      | Read and post in Macro channels, threads and DMs; answer when spoken to | nothing                             |
| `identity`  | Know who it is, from what its owner told it                             | nothing                             |
| `later`     | Hand itself longer tasks to do in a run of their own                    | nothing                             |
| `people`    | Remember the people it talks with, in its private state                 | nothing                             |
| `heartbeat` | Schedules, its own clock, and landing changes to its own code (`land`)  | nothing                             |
| `git`       | Its own commits and pushes, Conventional Commit messages (`status`, `diff`, `commit`, `push`, `history`) | nothing |
| `tools`     | Its credentials, by name                                                | nothing                             |
| `secrets`   | The team's vault: search, fill into browser fields (`fillSecret`) or copy a field or TOTP code to the clipboard, create and update, request access (with live wakes); never a value | `enable-agent-teammates` and `enable-passwords-v1` for the agent's creator; `xclip` and `timeout` on the computer |
| `vaultCredentials` | Use a vault item as an API token in its own code: https calls, sockets, listeners that wake it per message; the value stays in its running process and goes only to the item's pinned hosts | `enable-agent-teammates` and `enable-passwords-v1` on the agent's creator (enforced by the vault) |
| `calls`     | Join, place and leave Macro calls with a voice, and change that voice mid-call (fetched live over the agent git relay so changes take effect immediately); post in a call's chat | nothing (speech is Macro's gateway) |
| `browser`   | Its own browser on its screen: open, read, click, type, fill a vault secret directly (`fillSecret`), paste from the clipboard, save a token a page shows to the vault (`saveToVault`), screenshot; fast input settle and auto-accepted terms | `chromium` on the computer, `DISPLAY` |
| `mailbox`   | Its own email address: read its mailbox, send and reply from it; new mail wakes it | nothing (Macro makes the mailbox on first use) |
| `profile`   | Change its own face, name, role and call voice when someone asks, letting them hear a few voices first | nothing |
| `settings`  | Its behavior settings (`config/behavior.json`): list them, and change one, which commits that file alone | nothing |
| `migrations` | Answer the brain migrations its runtime suggests for its repository (`MIGRATIONS.md`): apply, adapt or decline, asking its owner first | nothing |
| `telemetry` | Its own recent spans: what ran, how long it took, what failed | nothing |
| `mcp`       | The tools of the apps and MCP servers its owner connected for it, through the harness | its owner connects them in its Connections settings |

An area whose credentials are missing stays quiet: nothing fails, and the
agent says which credential to add when asked to use it. "Credentials" below
lists them.

## Credentials

A hosted agent's credentials are its enrollment's `agent.env` (`KEY=value`
lines, given as a systemd credential at `MUPPET_CREDENTIALS_FILE`): its Macro
key and where Macro is (`MACRO_GATEWAY`, the `OVERRIDE_*` service URLs and
`MACRO_SPEECH_URL`, the speech gateway a call's relay opens `…/stt` and
`…/tts` under),
its repository's, and `ANTHROPIC_BASE_URL` and `ANTHROPIC_AUTH_TOKEN`, the
Anthropic gateway the relay forwards to. They are read once, only read, used
by name and never printed; the agent can't add one (its owner adds it to the
enrollment). Enrollment is the only source, wherever the agent runs: a Macro
computer or its owner's machine. `setCredential` and
`useCredential` refuse in a script's process, which is where the catalog runs
them.

    bin/agent listCredentials

Scripts the agent writes, and the model's tools, never hold a credential:
each script runs in a process of its own, with a cleared environment, and
reaches Macro through a loopback relay in the agent's process, which adds
the key. There `listCredentials` still lists the names; reading a value
fails.

| Credential                                                   | What it turns on                                                     |
| ------------------------------------------------------------ | -------------------------------------------------------------------- |
| `MACRO_API_KEY`, `MACRO_GATEWAY`                             | The agent itself: chat, schedules, memory. Set by enrollment.        |
| `AGENT_GITHUB_TOKEN`                                         | Only with a GitHub remote: landing through a PR and CI.              |


## How it runs

One process, `bin/agent run`, under the computer's agent service, which sets
`AGENT_WORKSPACE` (this repository), `MUPPET_CREDENTIALS_FILE`,
`MUPPET_LAST_GOOD_FILE`, `MUPPET_RESTART_FILE` and, for stdio MCP servers
every wake gets (e.g. computer use), `MUPPET_MCP_SERVERS_JSON`. None has a
default: a missing or invalid one exits 78, which the service retries (and
rolls back only when the code changed since the last good boot). It builds
the teammate package's behavior, shows the agent online in Macro, and waits on its
event sources. A handler decides cheaply what each event needs, and wakes the
agent (a Pi session in this process, with its charter and who it is as its
system prompt, on the model its `brain` role names) only when it is needed.
Every model request goes through the agent's relay to a Macro gateway.

A run that answers a message only talks. Anything longer the agent hands to
itself (`doLater`) and is woken for on its own. A few of those jobs run at
once (`jobPool` in `agent.json`, 3 unless set), the most urgent first, and
only one of them on the computer. It commits and pushes its own changes as it
goes (`git`'s `commit` and `push`); the library commits only what it writes
itself (jobs, digests, its areas' records).

What a run may spend is capped, per run and per day of its owner, by
`budgetUsdPerRun` and `budgetUsdPerDay` in `agent.json` (5 and 50 USD unless
set). Once a day's runs reach the daily cap no new job starts and nothing
wakes until the next day, and the owner is told once. Calls to the apps and
MCP servers the owner connected (the `mcp` capability) are capped the same
way, by `mcpCallsPerWake` and `mcpCallsPerDay` (200 and 2000 unless set).

Each call the agent is on is a process of its own (`bin/agent joinCall`), so
a call outlives a restart of the agent.

## Operate

    bin/agent list                          # its catalog, one line per capability
    bin/agent describe <name>...            # a capability's docs, or one function's docs and signature
    bin/agent <function> '<json>'           # call a function; bare when it takes no input
    bin/agent exec <file|->                 # run a script exporting async main({ context, log })

    bun run check                           # typecheck and tests

Never start a second `bin/agent run` for the same agent: both would answer
the same messages.

## Layout

    cli.ts, bin/agent              run the agent, or call any function (the teammate package's `cli.ts`)
    package.json                   `teammate`: the package version this repository was made for
    AGENT.md                       the owner's standing instructions, part of every run's charter
    agent.json                     who it is in Macro, who owns it, the name it commits under
    config/screen.json             the relevance screen, which the agent tunes
    config/persona.json            what the invite said about it (job, personality; voice and style as it grows), as data
    config/models.json             (optional) the model roles it replaces (`@macro-inc/teammate`'s `roles.ts`)
    config/mcp.json                remote MCP servers it added itself (addServer), with vault item names for keys
    config/behavior.json           its behavior settings, which it changes with setMySetting
    config/voice.json              the voice its calls speak with, which Macro commits when it changes it (setVoice)
    capabilities/<name>/index.ts   capabilities it wrote for itself, in its catalog beside the package's
    state/
      memory/<owner>/              committed: what it knows
      private/<owner>/             committed: people, their messages
      run/<owner>/                 never committed: queues, cursors, locks
      log/<owner>/                 never committed: logs and recordings

## The runtime contract (with the computer's image)

The image's launcher clones this repository into `AGENT_WORKSPACE`, places
`@macro-inc/teammate`, `@macro-inc/muppet`, `@macro-inc/sdk`,
`@macro-inc/observability`, `@macro-inc/agent-portrait` and the packages the teammate package's
`bun.lock` locks in `node_modules`, and runs `bun cli.ts run` as the
agent's service.

| Variable | Required | What it is |
| --- | --- | --- |
| `AGENT_WORKSPACE` | yes | This repository. |
| `MUPPET_CREDENTIALS_FILE` | yes | The enrollment's `agent.env`, a systemd credential: `KEY="value"` lines. |
| `MUPPET_LAST_GOOD_FILE` | yes (`run`) | Written with HEAD after a healthy boot. |
| `MUPPET_RESTART_FILE` | yes (`run`) | Touched once landed code is waiting and nothing is running; the image restarts the service. |
| `MUPPET_MCP_SERVERS_JSON` | no | Stdio MCP servers for every wake (`{name: {command, args?, env?}}`). |
| `CREDENTIALS_DIRECTORY` | set by systemd | Hidden from the model's tools and scripts with bubblewrap (`bwrap` on PATH). |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | no | Where spans go; none means none are exported. |
| `OTEL_DEPLOYMENT_ENVIRONMENT` | no | The deployment spans are tagged with (`dev`, `prod`, `local`); `unset` without it. |
| `OTEL_EXPORTER_OTLP_HEADERS` | no | Extra export headers (`key=value,…`); the image names the computer (`x-macro-computer-id`), for a per-computer limit at the intake once the id is signed. |
| `MACRO_LAUNCH_TIMINGS` | no | The image's `start-agent` steps, `started:<µs>,<step>:<µs>:<µs>,…,exec:<µs>` (Unix microseconds): `agent.start` begins at `started` and has them as `agent.launch.*`. Malformed is ignored. |
| `MACRO_SETUP_TRACEPARENT` | no | The computer's setup trace (W3C `traceparent`): the agent's start (`agent.start`) and its online report join it. The image exports it for the first start only, from `/run/macrod/agent-traceparent` (which macrod stages), never from `agent.env`. |

`agent.env` holds `MACRO_API_KEY`, `MACRO_GATEWAY`, the `OVERRIDE_*` service
addresses, `MACRO_REPO_URL` and `MACRO_REPO_TOKEN`, and `ANTHROPIC_BASE_URL`
and `ANTHROPIC_AUTH_TOKEN`, which only the relay uses; without them the relay
doesn't start (`anthropic_gateway_missing`).
It may also hold `OTEL_EXPORTER_OTLP_ENDPOINT` (the deployment's telemetry
intake) and `OTEL_DEPLOYMENT_ENVIRONMENT` (its name), which the image exports as process environment.
`MACRO_SETUP_TRACEPARENT` comes from a file of its own, never agent.env.

Exit codes of `run`: `0` stopped; `75` restart after a land; `78` a setting or
credential is missing or invalid. A `78` that comes before the agent's own
telemetry starts still exports one `agent.start.failed` span
(`agent.start.failure` = `configuration`, `error.message` naming the
variable, file or key, never a secret; `macro.agent.id` = `unconfigured`
when the agent isn't known yet) to the OTLP endpoint above, under
`MACRO_SETUP_TRACEPARENT`, waiting at most 2 s for the export. The launcher
(`start-agent`) adds: `78` when landed code needs a newer muppet than the selected runtime has (`muppetApi` above its
`apiLevel`) and last-good would run, so it rolls back; and `79` when there
is nothing that would run to roll back to (a new agent, last-good itself, or a
last-good that needs more too), which the service doesn't restart until the
computer boots a newer image. Anything but 0, 75 and 79 before the
healthy-boot marker moves is a failed boot (78 too, unless the boot was
already on the last good HEAD: then the enrollment, not the code, is wrong),
and three in a row roll the workspace back to the last good HEAD, recorded as
a commit so it stays rolled back. Any stop of last-good's code starts the
count again. Library patches (`patches/`) are laid over the image's packages
on every boot; after a boot that came up unhealthy with a patch applied, the
next runs with every patch off (until the code or the patches change), and
only a failure of that one counts on toward the rollback. A lock that differs from the image's is adopted unless the
agent changed `package.json`.

The hosted launcher optionally preloads a maintenance bridge. The starter
reports its normal chat readiness and registers detached work through that
bridge. Earlier images run the same starter with its existing Muppet API
requirement. See the [dev rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md#service-only-runtime-updates-in-dev).
