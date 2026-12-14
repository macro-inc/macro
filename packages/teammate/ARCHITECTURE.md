# How the agent is built

The agent is a model on Pi, woken by events, built on the muppet library
(`@macro-inc/muppet`). What it does is this package, `@macro-inc/teammate`;
both are in its repository's `node_modules`. Its charter is
`behavior/prompt/charter.ts` around the owner's `AGENT.md`; this file is how
the code is laid out and the rules it keeps.

Never modify muppet or this package from an agent's repository: they are
updated with its computer. An agent extends itself with capabilities of its
own (below).

## The shape

Muppet's `DESIGN.md` (in `~/muppet`) is the model: behavior is declarative
TypeScript, state is data, and the two never mix.

This package:

```
index.ts                       builds the real context, the agent and the behavior
.migrations/<NN>/              brain migrations this release carries, read from here (docs/design/brain-migrations.md); checked by capabilities/migrations/test
cli.ts                         run the agent, or call any function from a shell (the repository's bin/agent)
patches.ts                     the boot's patches: the launcher lays the agent's patches/ over the image's packages before it starts
behavior/
  index.ts                     the whole behavior, composed from the areas
  context/                     the one place IO happens: disk, clock, shell, credentials, Macro, the relay
  agent/                       Pi, model roles, limits per event, and guards
  events/sources/<area>.ts     where events come from
  events/handlers/<area>.ts    what happens when one fires
  prompt/                      the charter (`charter.ts`, `charter/*.md`) and `fill`
  redaction/                   secrets masked out of what the agent sees and records
  capabilities/patches/        the agent's patches to its libraries: writing one (patchLibrary, recordPatch), what each boot made of them
  capabilities/<area>/         what the agent can do, its prompts (`*.md`), and all of the area's logic
```

An agent's repository (rendered from `packages/starter-agent`):

```
cli.ts, bin/agent              this package's cli.ts
agent.json                     who it is in Macro, who owns it, the name it commits under
AGENT.md                       the owner's standing instructions, part of the charter
config/                        screen, persona, behavior settings, skill settings, and model role overrides
capabilities/<name>/index.ts   its own capabilities, exporting `capability`, in its catalog beside these
MIGRATIONS.md, .migrations/    brain migrations it answered: .migrations/<NN>/{MIGRATION.md,main.ts}, the record, written by applyMigration or declineMigration
state/
  memory/<owner>/              committed: what the agent knows, and its durable records
  private/<owner>/             committed: people, their messages, screenshots
  run/<owner>/                 never committed: queues, cursors, locks, per-run records
  log/<owner>/                 never committed: logs and recordings (telemetry keeps the record)
```

## Model roles

`behavior/agent/roles.json` ships with the runtime. Pi uses `brain` (at
`medium` thinking) for wakes and job retries alike, `quick` for short side
questions, and `vision` for image reasoning; `deep` also defaults to `medium`
(kept for `config/models.json` overrides and reflection/tidying skills). The
wake span records the role, model, and thinking level. `decide` is fixed to the
platform's Jev decision endpoint. Voice calls use their own Pi session on the
`call` role.
`listen` is not a Pi model: a listening session sends its sound windows to
it directly (`capabilities/listening/DESIGN.md`), so it must be a Google
model the brain gateway lets hear audio.

Side calls made for a wake send its ID to the model gateway so the spending
cap can recognize work that already started. This includes capability scripts
and appraisals after a reply. Standalone call-watcher judgments start new work
and send no wake ID.

A teammate can replace whole role entries in `config/models.json`.
Each entry has a provider-qualified `model` and a `thinking` level. The
runtime reads and validates the file at startup, rejecting unknown roles
or keys. The legacy `agent.json` keys `model` and `thinking` are ignored
with one startup warning until existing repositories apply migration 01.
Any other `agent.json` key the runtime doesn't know is ignored too, never a
reason not to start, since the harness's template can be newer than the
image's runtime: it is reported as `teammate.settings.unknown_keys`, as
`settings.unknown_keys` on `agent.start`, and in the heartbeat's
"Your settings" section.
The eval can use the same overrides without changing a teammate's
repository. `bin/agent eval --role-maps arms.json --arms pi,candidate`
compares the shipped roles with the `candidate` overrides in the JSON
file. The file maps arm names to objects in the same format as
`config/models.json`. Fixtures run independent wakes on `brain` by default.
Use `--wake-role quick`, `vision`, or `deep` to run the same fixtures with
that role's model and thinking level. The judge uses a separate model.

`chat` is the worked example of an area. Read these before writing another:
`behavior/capabilities/chat/*`, `behavior/events/sources/chat.ts`,
`behavior/events/handlers/chat.ts`, `behavior/index.ts`, `behavior/context/*`.

## Testing

`testing/` is the kit capability tests are written with (fake context, ports,
scenarios); `TESTING.md` is the guide. Land refuses a new capability with no
test beside it and records every check in `state/jobs/tests/<day>.jsonl`.

## Traces

Every process of the agent's exports OTLP to the endpoint the computer names
(on dev, the analytics proxy, which forwards everything to Datadog us5),
as service `macro-agent`, with no sampling. Each span carries `computer_id`
(the harness's name for it), `macro.agent.id` (a hash, never the
account's email) and, on a Firecracker computer, `computer.image`: the image
its system disk runs, e.g. `macro-box-agent/2026-12-03f`, which the host
names in MMDS each boot, `macro-restore` writes to `/run/macro/image` and
`start-agent` passes as `MACRO_COMPUTER_IMAGE` (an image's files can't know
the name they're published under). Beside it, `agent.runtime.id` (the
runtime: `image` for the image's own, else a runtime update's
`<version>:<digest>`) and `agent.runtime.revision` (the agent repository's
commit it runs), from `start-agent`'s `MACRO_AGENT_RUNTIME_ID` and
`MACRO_AGENT_RUNTIME_REVISION`. All are resource attributes, left out when
unset, so they are on every span (`agent.start` and
`captcha.solve_captcha` included) and a script's process gets them too. A wake is one trace, joined across processes by
traceparent: `agent.wake` (`agent.wake_id`) → `execute_tool
RunCapabilityScript` → `agent.capability_script` (the agent's process:
`agent.wake_id`, `agent.script_outcome`) → `agent.capability_script.exec`
(the script's process: `agent.script_interrupted` when its time limit,
or an error nothing caught, ended it) → `browser.request` → `browser.step`
(the agent's process again: `browser.step`, `browser.host`,
`computer.outcome`, `browser.tab_index`/`tab_count`,
`browser.tabs_opened`/`tabs_closed`/`dialogs`/`downloads`,
`browser.target_id` on a `page` step; `browser.screenshot_area`
(`page`, `region`, `element`, `screen`), `_bytes`, `_width`, `_height` and
`_masked` on a screenshot; `browser.danger` (`browser/danger.ts`:
`payment`, `send_money`, `delete_data`, `irreversible_submit`,
`share_secret`, `post_publicly`, `accept_terms`; the eighth,
`contact_outsider`, is checked at sendMyEmail, postMessage and dmPerson by
`approvals/contact.ts`) with outcome `refused` on a step refused as
dangerous), and `browser.with_page` (the script's,
`browser.target_id`). A message sent with screenshots is a
`chat.screenshots.send` span (`chat.screenshots.to`: `post`, `reply` or
`dm`; `.count`, `.bytes`). CAPTCHA spans (`captcha.*`) carry
`captcha.run_id` and `captcha.outcome`. A command's process flushes its
spans before it exits, however it ends; a script past its time limit is
asked to stop (SIGTERM to its process group, through bwrap) and killed
only `stopGraceMs` later, so it can.

In Datadog an OTLP span's name is its `resource_name`; `operation_name` is
its kind (`Internal`), so `operation_name:browser.step` finds nothing. To
read a wake's browser steps: `service:macro-agent @agent.wake_id:<wake id>`,
open the trace. Or by computer: `service:macro-agent
resource_name:browser.step @computer_id:<computer uuid>`, and by CAPTCHA
run: `resource_name:captcha.solve_captcha @captcha.run_id:<run id>`, and
by image: `resource_name:captcha.solve_captcha
@computer.image:macro-box-agent/2026-12-03f` (or `@agent.runtime.id:<id>`).
On dev every teammate span is kept by a retention filter
(`infra/stacks/monitoring/monitors/teammate-traces.ts`); elsewhere one
older than Datadog's 15-minute live window is there only if sampling kept
its trace.

## Server events

Macro keeps one ordered, durable log per agent of the server events that wake
it (`crates/ai/teammates/teammate_events`): a message, mail, a person taking or handing back
control of its computer, credits back, and `events.overflowed` when it fell
too far behind. `events/sources/teammate-events.ts` reads it with muppet's
`serverEvents`, long-polling `macro.me.teammateEvents` (`teammateEvents`):
in log order, at least once, so a handler dedupes by the event's `id`. Once
every handler has finished an event, its receipt goes to
`state/run/server-events/cursor.json` and the log is acked
(`macro.me.ackTeammateEvents`); after a crash, an update or a hibernation the
next read starts from the receipt. `events/handlers/teammate-events.ts` logs
each kind (`state/log/teammate-events.jsonl`) and hands it to its area
(`handledBy`): `mail.received` catches the mailbox up
(`capabilities/mailbox/arrivals.ts`: the arrivals since the ledger's cursor,
the one the event names in its trace), and its receipt waits for that.
The other areas still hear of their events their own way until they move
onto the log. Spans: `teammate.event.deliver`
(kind, seq, id; a child of the producer's trace) and `teammate.event.ack`
(seq, `lag_ms` since the event happened), never a payload.

## An area

An area is four things, each a muppet behavior fragment, wired together once
in `behavior/index.ts`:

1. **Context** — `capabilities/<area>/context.ts` exports
   `<area>Context(base: Base)`, which returns `behavior<Base>().decorate({...})`
   with the area's ports and in-memory state, and the type
   `<Area>Context = ContextOf<ReturnType<typeof <area>Context>>`. It is called
   exactly once, so its values are shared by everything in the process.
2. **Capabilities** — `capabilities/<area>/index.ts` exports the area's
   functions, ordinary typed functions of the context and one input object;
   one `module({ name, summary, docs, file: import.meta.path, functions })`
   that lists them; and
   `<area>Capabilities = behavior<<Area>Context>().capability(<module>)`.
   A function's doc comment and its types are its documentation: `describe`
   reads both from the code. There are no input or output schemas. `tasks`
   is the worked example of this part.
3. **Sources** — `events/sources/<area>.ts` exports
   `<area>Sources(context)`, returning `behavior().source({...})`. Sources are
   lazy: nothing connects, polls or spawns until the source is first read, so
   building the behavior (which `bin/agent <capability>` does) starts nothing.
4. **Handlers** — `events/handlers/<area>.ts` exports
   `<area>Handlers(sources)`, returning
   `behavior<<Area>Context>().use(sources).on(...)`.

A handler decides cheaply and wakes the agent (`context.wake(request)`) only when
it is needed. The agent then acts through code mode: it writes a script that
imports the functions it needs and calls them with `context`, in a process
of its own (`bin/agent exec`), which builds the same context with no
credential values: Macro is reached through the running agent's loopback
relay (`behavior/context/relay.ts`), which holds the key. So nothing a
script keeps in memory outlives it, and areas share state through disk,
not a script's memory. Anything outside the process (a call's brain, a person at a shell) calls the same functions with `bin/agent <name> '<json>'`,
or runs a script with `bin/agent exec`. So **anything the agent can be asked to do is
a function of a capability**: it can be run by hand, read in a log, and
scheduled.

**Every script is type-checked before it runs**, against this repository's
own code, by a TypeScript language service (`index.ts`), in the process that
runs it. One that doesn't type-check is never written or run; the
compiler's errors come back instead. `bin/agent <name> '<json>'` is a one-line
script with the JSON written into it, so it is checked the same way: a
mistyped flag, or input the function doesn't take, never reaches the
function. The type checker is the only thing that checks a function's input,
so a rule a type can't state (a string that mustn't be empty, a number that
must be positive, a name that mustn't be a flag) is checked inside the
function, with a plain check that throws a clear error. A capability
function never parses its own input with zod; zod is for data another program
produced (a hook's JSON, a file read back, an API's reply). A test calls
a function the way the command line does with `invoke` from `test/invoke.ts`.

Areas talk through events and the context, not imports of each other's
internals:

- **Hooks.** `sources.hooks.preWake` adds to a wake's system prompt: an
  area exports a `Section` (who the agent is, the tasks it has handed
  itself, the tasks running now, people cards, secrets decided), and `behavior/index.ts` lists them
  once in `sectionsInOrder` (`events/handlers/prompt.ts`), so they always
  come in that order; `postReply` and `failed` (one hook, told apart by `kind`) react
  after. A hook handler reads `wake.event.name` and parses
  `wake.event.payload` with the owning area's zod schema to decide if the
  wake concerns it.
- **Sources another area pushes to**, e.g. chat's `unanswered`.
- **Schedules.** Anything on a clock is a schedule (`@macro-inc/muppet/utilities/schedules`,
  already wired): a handler on `sources.schedules` acts on the firing's
  `name`. Declare a standing schedule by ensuring it exists at startup
  (see lib's `examples/heartbeat/index.ts`), never by a timer of your own.
- **Per-event limits.** A wake's budget and time limit come from
  `behavior/agent/profile.ts`, by source name.

Long-lived children (a call's voice session, the share browser) are processes the agent starts through `shell.start`, running
`bin/agent <capability>`; they are recorded in `state/run/<owner>/` so a
restart can find them.

## An agent's own capability

`capabilities/<name>/index.ts` in the agent's repository exports `capability`,
a `module(...)` like an area's, whose functions take `Context` (from
`behavior/index.ts`) first. `index.ts` loads them when a command first needs
the behavior (`behavior/context/own.ts`; never for `guard`) and adds them to
the catalog. One that exports no module, or takes a name the catalog already
has, fails the boot and every command but `guard`. They run in the agent's
own process, as the agent's code always has: `land` is their gate, and they
keep the same rules as this package's code.

## Rules (from muppet's STYLE.md, and the agent's own lessons)

- **Use the type system fully. No type casts**: no `as X`, no `as unknown as`,
  no `!`, no `any`. (`as const` is fine.) Data from outside (JSON files, SDK
  payloads the types don't cover, process output, model output) is parsed
  with zod at the boundary. What a script or `bin/agent` passes a function is
  not such a boundary: the compiler has checked it. If the SDK's types are wrong, parse `unknown`.
- **Pure functions; no IO outside the context.** A function never reads the
  clock, disk, network, environment or `process` on its own: it is given a
  `Clock`, `Disk`, `Shell`, `Credentials`, `Macro`, or a port you define, through
  the context. The only modules that import `node:*`, `Bun.*`, an SDK client
  constructor, or touch `process` are `behavior/context/*`, an area's
  `context.ts` (where its real ports are built), `index.ts` and `cli.ts`.
- **Never refer to a path by anything other than a variable.** No path
  literals inline. State paths come from `state.memory(owner)`, `.private`,
  `.run`, `.log`, `.sharedFile(name)` joined with named constants; settings
  that are places or ids live in `behavior/context/config.ts` or the area's
  own `config.ts`.
- **No classes.** Objects of functions, made by a function that takes its
  dependencies.
- **The decision is pure; the IO is thin.** The part that decides takes facts
  and returns actions, and is where the tests are. Tests sit in
  `capabilities/<area>/test/*.test.ts`, use `bun:test`, never touch the
  network, and never sleep: time is a `Clock` you move.
- **Time goes through Temporal** (`@macro-inc/muppet/utilities/time`;
  `temporal-polyfill` installs it, since this Bun has none, with types from
  `temporal-spec`). No `Date`, no epoch
  arithmetic, no comparing ISO strings.
- **Secrets come from `credentials.get(name)`** and go no further: never
  printed, logged, written to state, or put in a process's arguments. A child
  process gets one through `env`, by name: children start from a cleared
  environment (`behavior/context/children.ts`), never this process's. Only
  the agent's own process can read one; in a script's process `get` refuses.
  A hosted agent's credentials are its enrollment's and can't be `set`.
- **Managing a Macro account holds no token**
  (`capabilities/account-manager/`): once a person approves, Macro lets the
  agent's own account act for theirs through the grant. Only the agent's own
  process acts so: `managedMacro` proxies SDK requests through
  `/local/account-manager/as/<person>/<service>`, which sends the agent's own
  key and `x-macro-account-manager-grant`. The relay and that proxy drop any
  grant header a script sends (the grant id is no secret), so a script's own
  calls always act as the agent. Readiness is what Macro says, cached in
  memory (`person → grantId`) and forgotten when a 401 is confirmed as the
  grant ending. At startup the process deletes the tokens directory runtimes
  before delegation kept (`state/run/account-manager/tokens`); `hiding()` in
  `behavior/context/startup.ts` still overlays `state/run/account-manager`.
- **What the agent sees or records is masked** (`behavior/redaction`:
  known token shapes and long random strings): browser snapshots, script
  results, other tools' output (not a file's content, which may be written
  back), `log.event` entries and span attributes. It is best effort, not a
  reason to print a secret.
- **State by bucket.** Choose the bucket by what the data is; anything about
  a person or from a person is `private`. One writer per file. Whole-file
  writes go through `disk.write` (atomic).
- **A system that runs on its own needs a log you can read back**:
  `log.event(stream, entry)`, and a capability that reports on it.
- **The agent's git identity is its environment** (`base.environment()`), never git
  config. Children that run git or gh get it through `env`.
- **Comments say why**, in plain sentences, like the surrounding code. Format
  like the surrounding code: two spaces, single quotes.

## Commands

```sh
bun install                                   # once per checkout or worktree
bunx tsc --noEmit -p .                        # typecheck
bun test                                      # tests
bin/agent list                                # the catalog
bin/agent <function> '<json>'
```

Don't start `bin/agent run` beside a running agent: both would answer the
same messages. Live tests message or call the owner and nobody else; keep
them few and say they are tests.
