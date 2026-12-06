# Warm script host for teammate capability scripts

Status: proposal. This design assumes the Pi-only world of #12714: Pi is the
only brain, and `RunCapabilityScript` is its tool.

## Problem

Every `RunCapabilityScript` call starts a cold process:
`bwrap … bun cli.ts exec --result-line -`
(`packages/teammate/index.ts` `scripts.run`, `packages/muppet/core/code.ts`
`inSubprocess`). Before the script's `main` runs, that process:

- imports the whole runtime graph (`cli.ts` → `commands.ts` → `index.ts`);
- starts telemetry;
- runs `startup()` and `makeBase()`;
- builds the full behavior with `built()`.

On a dev computer, the exec span (`agent.capability_script.exec`) of a script
that made one 0.1 s HTTP call took 3.1 s. Several scripts in one wake pay that
cost several times. A 25 s first wake spent about 8.5 s in two scripts. Most
of that time is the import.

Two smaller fixes go in first, and they make the cold path cheaper:

- **#13156** loads Playwright on first browser use. The behavior import drops
  from about 850 ms to about 440 ms with a warm cache, measured on a dev box.
- **Transpiler cache for children (#13158):** script processes now get
  `BUN_RUNTIME_TRANSPILER_CACHE_PATH`. Before, they transpiled the runtime
  again on every run (about 1.35 s cold versus 0.85 s cached on the same box).

## Proposal: one pre-started, single-use host

The agent keeps one **spare host**. A spare host is a script process that has
already paid the start cost and is waiting for exactly one script. Each
script then works like this:

1. **Check.** The parent type-checks the script on its warm checker thread,
   as it does today.
2. **Hand over.** The parent takes the spare host and writes one job to its
   stdin: `{source, checkedHash, wakeId, invocationId, traceparent,
   deadline}`. It starts the next spare host at once.
3. **Run.** The host builds the per-wake parts of its context, runs `main`,
   writes the `\0muppet-result\0` line and exits. That is today's result
   protocol, unchanged.

A host runs at most one script. Nothing a script keeps in memory reaches
another script. The prompt's promise ("nothing it keeps in memory outlives
it") stays true.

### What moves from process start to the job

Today, a script process reads the wake from its environment at start:

- `MUPPET_WAKE_ID` and `MUPPET_INVOCATION_ID`, used for receipts, relayed
  effects, the secrets session and credentials (`startup.invocation`,
  `chat/context.ts`, `secrets/context.ts`, `credentials/context.ts`);
- `TRACEPARENT`;
- `MUPPET_SCRIPT_CHECKED`.

The host has no wake when it starts. Those readers instead take them from a
**job** value handed to `built()` when the job arrives. The rest of the start
happens before the job:

- module import;
- telemetry init;
- `startup()` and `makeBase()`;
- the relay URL and token, which are fixed for the agent process's life.

Telemetry joins the job's `traceparent` with the same `underParent` the exec
path uses now. The host's start gets its own span, `agent.script_host.start`.
The job's spans are children of the parent's `scriptSpan`, as today.

### Isolation: what stays exactly as today

The spare host is started the same way the cold process is today. It uses the
same `started.sandbox` prefix: bwrap with a tmpfs over `$CREDENTIALS_DIRECTORY`.
It gets the same scrubbed `childEnvironment`:

- the baseline variables;
- `wiring.relayed()`: the relay URL, the relay token, and the credential
  names only;
- the telemetry environment.

So these guarantees don't change:

- **Credentials.** Neither the environment nor the credentials directory
  reaches it. `credentials.get` and `credentials.set` throw, and only names
  are available.
- **Macro.** It reaches Macro only through the loopback relay, with the
  per-process relay token. The relay swaps in the real key.
- **Disk.** It sees the same filesystem view, and nothing more.
- **Effects.** Effects dedupe per `(wakeId, invocationId)` through the
  relay's `/local/effects` route. The ids now come from the job instead of
  the environment, and the values are the same.

A spare host does hold the relay token while it waits. That is the same
token every script process holds today. Starting the host earlier adds no
new capability.

### Code freshness

A cold script today imports the agent's own modules as they are on disk at
run time. A spare host imports them at its start, so an agent that edits
`behavior/` after the spare host started would get stale modules.

To prevent that, the parent records a **code generation**. It is a counter
bumped by a watcher on the workspace's tracked source (`*.ts` and
`package.json` outside `.scripts/`, `state/` and `node_modules/`). Each spare
host is tagged with the generation it started under. A spare host from an
older generation is killed and replaced, and the job waits for the new host.
No job ever runs on stale code.

The prompt's sentence "the versions your running process started with" is
wrong today for subprocess scripts. It is corrected to "the code on disk when
the script runs".

### Crash, timeout and leak handling

These close today's gaps as well. Today the timeout kills only the bwrap
process, nothing does a process-group kill, and `KillMode=process` leaves
scripts running across agent restarts.

- **Whole tree dies together.** The bwrap prefix gains `--die-with-parent`
  and `--unshare-pid`. The host is init of its own pid namespace, so killing
  bwrap ends the host and everything it spawned, including Bun `$` programs.
  A script's process tree can no longer outlive its deadline or the agent.
- **Deadline.** The deadline is unchanged: the parent's `shell.run` timeout
  (10 min for check plus run). On expiry the parent sends SIGKILL to bwrap
  and stops waiting on the pipes, so an orphan holding stdout can't stall the
  result. It reports "the script was stopped after Xms", with
  `outcome=timed_out` on the span.
- **Spare host dies while idle.** For example, the OOM killer, or a module
  that throws at import. The parent sees the exit, records
  `agent.script_host.exit` with the exit code, and starts a new host with
  backoff of 1 s, 5 s, then 30 s.
- **Failing to start.** A host that can't start three times in a row puts
  the area in a failed state that the health report shows. The import error
  is sent to the wake as the script's error. Nothing silently falls back: a
  job always runs on a host, and when none is ready it waits for the one
  being started.
- **Script crash.** A host that dies mid-job without a result line gives
  today's `exited N without a result: <stderr tail>`. The next job gets the
  host the parent already started.
- **Memory.** There is one spare host at a time. That is one extra resident
  runtime, roughly the size of the agent's own process before its first
  wake; we measure it on a computer before rollout. One spare host is
  enough: scripts in a wake are seconds apart, which covers a spare host's
  start (about 0.5–1 s on a computer with the cache).
- **Agent restart.** `--die-with-parent` ends the spare host and any running
  script with the agent. A script in flight during a restart belongs to a
  wake that has already ended, so ending it is correct. Today such scripts
  keep running unattended.

### Expected time per script

The figures below are for a trivial script (one Macro call) on a computer,
from the parent's spawn to `main` returning.

| | Today, dev image without the cache | Cold, with #13156 and the transpiler cache | Warm host |
| --- | --- | --- | --- |
| Process and sandbox start | ~50 ms | ~50 ms | 0 (already running) |
| Runtime import | ~2–2.5 s | ~0.4–0.8 s | 0 |
| Telemetry, `startup`, `makeBase` | ~100 ms | ~100 ms | 0 |
| `built()`, per-wake context | ~200 ms (estimated) | ~200 ms | ~50–100 ms (per-wake parts only) |
| Hand-over and result | ~10 ms | ~10 ms | ~10 ms |
| **Overhead per script** | **~3 s** | **~0.8–1.2 s** | **~0.1 s** |

The `built()` split is an estimate. The first step of building this is to
measure it, with `agent.capability_script.context` timed separately in the
host.

### Rollout and verification

- One PR, with no flag. It is the only script path, per the
  no-inert-features rule.
- Tests:
  - a host runs exactly one job;
  - a job's wake and invocation ids reach receipts and effects;
  - a stale generation is never used;
  - a deadline kills the whole tree;
  - a spare host that died is replaced.
  Each test uses the real `inSubprocess` protocol.
- Verification on a dev computer, with a trace showing:
  - `agent.capability_script.exec` under 200 ms for a trivial script;
  - `agent.script_host.start` off the wake's critical path;
  - no leftover processes after a timed-out script, checked with
    `ps --ppid` in the guest.

## Smaller follow-ups

These come after #12714.

- **TypeScript at start (~175 ms).** The reply-run guard
  (`behavior/agent/guards/reply-run.ts`) imports `typescript` to parse
  scripts. The guard is synchronous, so its parse becomes an async check, or
  moves onto the checker thread that already holds TypeScript.
- **Claude Agent SDK in voice (~105 ms).**
  `calls/context/voice.ts` imports `@anthropic-ai/claude-agent-sdk` for the
  call brain's `query`. In the Pi-only world, the call brain moves to Pi, or
  `query` is loaded when a call starts.
