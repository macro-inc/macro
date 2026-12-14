# Code execution in the agent harness

`ExecuteCode` accepts a TypeScript ES module exporting `main`. The agent harness
type-checks it against the SDK, then starts a fresh Deno 2.9.6 child for each
execution; there is no separate runner service. Macro SDK and Handlebars
imports are bundled ahead of time, with no per-run package download; Deno
strips the types.

```ts
import Handlebars from 'handlebars';

export async function main({ macro, session, execution }: CodeContext) {
  const results = await Promise.all([
    macro.ai.decide({ input: 'First message', questions: { urgent: 'Is this urgent?' } }),
    macro.ai.decide({ input: 'Second message', questions: { urgent: 'Is this urgent?' } }),
  ]);
  return {
    data: Handlebars.compile('Classified {{count}} messages')({ count: results.length }),
    reviews: [],
  };
}
```

The context also exposes `token`, `hosts` and `webAppUrl` for explicitly
constructing `new Macro({ token, hosts, webAppUrl })` after importing `Macro`
from `@macro-inc/sdk`. `webAppUrl` is the deployment's web app origin, so
`webUrl()` links point at the environment the run is in.
`session` and `execution` are handles supplied by the authenticated host.
SDK methods perform normal authenticated HTTP requests. Promise concurrency is
ordinary JavaScript concurrency: there is no per-call Rust tool dispatch or
stdin/stdout request/reply bridge.

`ExecutionService` owns process admission, type checking, queueing, deadlines,
cancellation, and shutdown. The Deno adapters implement its process and
checker ports.

## Type checking before a run

An attended program (agent session or public MCP `ExecuteCode`) is checked
with `deno check` before it waits for a process slot, against the SDK's
declarations, Handlebars' and `CodeContext` (`../core/src/context.rs`), the type
of `main`'s argument: `session` and `execution` are declared only when the run
has them. Checking is strict, so `main`'s argument and any parameter TypeScript
can't infer need types.

- Type errors: the run fails with `FailureCode::Compile` and no process
  starts. The message lists up to 20 of the checker's diagnostics, each with
  its code, the offending line and `at main.ts:<line>:<column>`. A member an
  SDK class or interface doesn't have (TS2339; a near miss is TS2551 with the
  checker's own suggestion) is followed by the members it has, inherited ones
  included (`sdk_members`). A string literal an SDK string union doesn't
  take (TS2322, or TS2345 for an argument) is followed by the union's values
  (`sdk_string_literals`), since the checker names only the alias. A name the
  program never declares (TS2304) is followed by where it comes from. A
  `CodeContext` field (`macro`, `execution`, …) gets the `main` signature that
  takes it, since a program written as a script has none; a session field in
  a run outside a session's code executions is said to be missing there. A
  name the SDK root exports (`sdk_root_export`) gets its import: `import type`
  for a type, `import` for a value or class.
- The checker is busy (every slot and queue place taken) or fails: the run
  fails (`Limit` or `Internal`) and doesn't run unchecked.
- A check inside the run counts against the run's deadline and is cancelled
  with it.
- A host can check first, with `ProgramExecutor::check_program`, before it
  asks for approval or mints a credential. The precheck takes one of the
  executor's admission places while it runs and has the run's timeout as its
  own deadline; the run's deadline starts when it is submitted, after any
  approval. A pass covers the next run of the same source (by SHA-256) and
  `ContextShape` within 30 minutes, which isn't checked again.
- `@ts-nocheck`, `@ts-ignore` and `@ts-expect-error` are refused as type
  errors: a program can't turn its check off.
- Routine saves share the checker, so under load a save can fail busy too.

A check is `deno check` in its own process from the environment's launcher
(on the code-execution service, a fresh single-use sandbox with an empty
`DENO_DIR`), about one to two seconds of one core and 250 MB. The service
admits 4 checks at once and queues 48 (`code_execution_sandbox::capacity`).
Each check is a `code_execution.check` span (`waited_ms`, `diagnostics`,
`outcome`), and the run's `code_execution.run` span records `check` (`passed`,
`prechecked`, `rejected`, `busy`, `failed` or `skipped`); a precheck is a
`code_execution.precheck` span.

Session authorization, execution journaling, and review policy belong to the
`agent_code_mode` domain; API services independently enforce the authenticated
user's permissions.

The harness persists source before execution, then final status and returned
JSON or error. New executions do not automatically journal each HTTP response.
The result is untrusted program output, not proof that an external write occurred.
Review cards load their separately saved records. Code completion does not wait
for a user to submit those reviews.

## Unattended programs

A host can run a program with nobody watching (a routine step) by setting
`RunEnvironment::unattended`. Then:

- the source is TypeScript (`main.ts`); Deno strips its types on load;
- `main` receives `macro` plus the host's `arguments`, never `token`, `hosts`
  or trace context;
- its result is kept whole; one larger than `Limits::max_result_bytes` as JSON
  fails with a message naming its size, instead of being summarized;
- it runs with the token's permissions, the owner's. A dry run (`dry_run`)
  answers each SDK write with an empty result and reports it as `skipped`;
  writes are the catalog's non-read operations (`operations.json` from
  `crates/ai/code_mode/code_mode_assets`, with each operation's method, path and `write`), and an operation
  missing from it counts as one. A dry run also refuses authenticated non-GET
  requests at `fetch` unless a read matches;
- it has no workers: `Worker` is undefined and worker modules throw.

A dry run is held back inside the process; the APIs don't know about it. A
host that must not write in a dry run also gives it a token that can't: the
agent harness signs a routine dry run's token with the `dry_run` scope
(`agent_correlation::scope`), so code written to get around the process's
dry run is refused by every SDK host.

`DenoEnvironment::check` (`src/deno/check.rs`) type-checks a TypeScript program
against the SDK's generated declarations (`sdk-types.json` from `crates/ai/code_mode/code_mode_assets`)
without running it, plus a module of `declare global` types the host supplies
(the type of `main`'s argument), in a `Profile::Check` process its launcher
starts. `CheckRequest::imports` says whether `handlebars` resolves, as it does
for attended programs (`SDK_AND_HANDLEBARS_IMPORTS`) and not for unattended
ones (`SDK_IMPORTS`); any other import is refused. It
skips checking declaration files (`skipLibCheck`), which took about 40% of
every check; a test checks the SDK's declarations under the pinned Deno
instead. `check_files` checks several modules together (up to 40), so one can
import another's types, and attributes each diagnostic to its file. An import
map sends every file URL outside the
check and the declarations to a root that doesn't exist, so a program can't
make the checker read, or quote, another file. `CheckReport::fingerprint` is
the SDK version plus a hash of the declarations actually checked against:
code that checked under one fingerprint stays valid until it changes.

## A program with a module

`ExecuteRequest::module` carries a second piece of TypeScript: untrusted code
(libraries, anything) the program calls as `module.<name>(...args)`, where
`module` is a field of `main`'s argument. Without a module a run is exactly
as before: same flags, files, frames and declarations.

```ts
// module
import ms from 'npm:ms@2.1.3';
export function duration(text: string) { return ms(text); }

// program
export async function main({ macro, module }: CodeContext) {
  return { data: await module.duration('2 days') };
}
```

- **Two isolates, one process.** The program runs as above, in the main
  isolate with the SDK and the token. The module runs in a Deno worker
  started with every permission off (`env`, `read`, `write`, `run`, `ffi`,
  `sys`, `import`) except `net` to one loopback address, the run's module
  proxy. Workers' own permissions need `--unstable-worker-options` on Deno
  2.9.6. Right after starting the worker the main isolate revokes its own
  grant for that address, so only the worker has it. A worker can't widen
  its permissions (a request is denied; a nested worker asking for more
  fails, one inheriting gets the same), and nothing of the main realm (the
  token, the SDK, stdin) reaches it.
- **Only plain data crosses.** `module.<name>(...)` copies its arguments as
  plain data (`src/deno/plain.mjs`: strings, finite numbers,
  booleans, null, arrays, plain objects), refusing functions, class
  instances (SDK objects among them), getters, symbols and cycles, then sends
  them as JSON text. The worker's host (`module_host.mjs`) calls the export
  and answers with JSON text; the main side checks each reply's size and
  parses it with its own `JSON.parse`, so the program receives plain data
  however the module behaves. Arguments and results are bounded by
  `Limits::max_module_value_bytes` (1 MiB) each; calls by
  `Limits::max_module_calls` (1000). A reply over the limit or not a reply
  stops the module; later calls fail.
- **Network: the public internet, never Macro.** The worker's `fetch`
  (`module_setup.mjs`) sends each request to the module proxy
  (`src/deno/module_egress.rs`) with the URL in a header. The proxy
  refuses Macro's hosts (every host of `macro_service_urls::ServiceUrls` in
  development, production and the current environment, every name under
  them, and the run's own SDK hosts), the addresses those names resolve to,
  load balancers and CDN distributions named by their provider's domain
  (`*.elb.amazonaws.com`, `*.elb.<region>.amazonaws.com`, `*.cloudfront.net`,
  `*.awsglobalaccelerator.com`: such a name reaches whoever's it is), a name
  whose DNS answer passes through a Macro host or a load balancer or CDN
  name Macro's hosts' own answers pass through (aliases are read from the
  answer, so a host behind an ALIAS record is matched by address only; a
  site aliasing someone else's balancer or distribution is fine), non-public addresses
  (`public_address`: private, loopback, link-local, CGNAT and the rest)
  after resolving the name and again in the resolver its connection uses, IP-literal URLs (a module names its host),
  URLs with credentials or other schemes, and (public addresses only, as
  deployed) any port but 80 and 443, which is all the code execution
  service's hosts reach (`port`, at once instead of a timeout). Each new connection's peer
  address is checked again before a request is sent on it. Names resolve
  fully qualified, so no search domain applies. Macro's addresses are what
  its hosts resolved to in the last five minutes: a module's own name
  pointing straight at a balancer address none of them returned isn't
  caught here, so a service must not trust a caller by its address alone.
  It follows no redirects: the worker's `fetch` follows them itself, each
  hop checked again. Sockets, WebSocket, `node:net`/`node:http` and fetches to any other
  address are denied by the worker's permissions, so the proxy is its only
  way out. It sends no trace context to third parties. Per run it allows
  `Limits::max_module_requests` (200) requests, redirect hops included;
  `Limits::max_module_response_bytes` (16 MiB) per response body and
  `Limits::max_module_total_response_bytes` (64 MiB) in all (a declared
  length over the limit is refused unread, an undeclared one is cut); and
  `Limits::module_request_timeout` (30 s) per request. Each request's
  `code_execution.module_egress` span names its destination (scheme, host
  and port, never the path or query), its refusal reason, its number and
  the bytes it carried.
- **npm.** A module imports packages as `npm:<name>@<version>` (a bare
  `handlebars` is the bundled copy, as for programs). Deno downloads them
  from the public registry and loads them without the worker's read
  permission. With `DirectLauncher` they go into a cache shared by runs
  (`<scratch>/npm`, linked into each run's `DENO_DIR`); a sandboxed run
  downloads into its own scratch, through a CONNECT tunnel that reaches only
  `registry.npmjs.org:443` (`src/deno/npm_egress.rs`); no install scripts run. A package not cached yet
  downloads within the run's deadline. Bare names other than `handlebars`
  don't resolve. Node built-ins outside `NODE_ALLOWED` stay unavailable, as
  the import map is the process's.
- **Loading without file reads.** The worker's main module is
  `module_host.mjs`, which statically imports `module_setup.mjs`, `plain.mjs`
  and `module.ts`: Deno loads that graph with the run's own read grant (its
  scratch directory, which holds nothing secret: the token arrives on
  stdin), then the worker runs with reads off. A static import of a file
  outside the scratch directory fails the module's load; a dynamic import
  or read of any file is denied.
- **Output.** The worker shares the process's stdout, so with a module every
  frame the bootstrap writes starts with a random per-run key the worker
  never sees; a line without it is the module's output, reported as a
  `module:` warning, never a frame. The module's `console` arrives as
  `module:` logs.
- **Limits.** The worker's heap is limited like the program's (the same V8
  flag applies per isolate), so a run with a module may hold twice the heap;
  over it the run fails with `Limit`, naming the module. CPU time is the
  process's (`Limits::max_cpu`), covering both threads. The worker dies with
  the run: deadline, cancellation, error or the program finishing.
- **Type checking.** The program is checked with `module` declared as
  `{ readonly [name: string]: (...args: unknown[]) => Promise<any> }`. The
  module itself isn't checked: its `npm:` imports would need their types,
  which a check doesn't download. A syntax error in it fails the calls
  into it with the loader's message.
- A module can't run unattended (`AdmissionError::UnattendedModule`), and
  is at most `Limits::max_source_bytes` like the program.

## A permission-gated run

A run whose request carries `approved_methods` (the SDK member keys the
agent permissions gate's analyzer found and its policy allowed) is
permission-gated. Without it nothing below happens. With it:

- **Audit (GRAMMAR.md Q2, audit mode).** The bootstrap loads
  `backstop.mjs` and the kind table (`code_mode_assets::KINDS`) before the
  program. It wraps every kind-table member on its SDK class, found through
  the bundle's `sdkReceivers` (class names are minified): methods and
  awaiting getters on their prototypes, lazy fields through the
  `field`/`mappedField` factories each handle builds them with, and the
  object-literal sub-objects (`execution.reviews`) of `main`'s context and of
  any handle a call goes through. Each call records its key as the analyzer
  names it: `tasks.create`, `Task.rename` and `Document.rename` (one
  inherited method, keyed by the class it is called on), `Task.name` (a
  lazy field), `Task.access.grant` (a sub-object, told apart by its owner).
  Only the program's own calls count: a call whose caller frame is in the
  SDK bundle or this runtime (a method calling another, a stream's paging)
  isn't recorded. A request-making call outside the approved set is
  reported, never refused. The terminal event's `audit` carries `called`,
  `unapproved` and `unwatched` (request-making members the backstop had no
  hook for: object-literal sub-objects of handles it never saw), the
  `code_execution.process` span counts them (`methods_called`,
  `methods_unapproved_count`, `methods_unapproved` naming up to 32,
  `methods_unwatched`) and warns on any unapproved call, and
  `ProgramExecutor::execute_program_audited` returns it.
- **The handle a request went through.** Requests to SDK hosts made during
  a call on a handle carry `x-macro-sdk-receiver: <Class>;id=<id>` (the
  owner's for a sub-object, the document's for a `DocumentVersion`), so a
  backend can refuse a handle whose class isn't what its id really is
  (`agent_permissions_inbound::handle_check`). That check refuses a gated
  request on a document without the header naming that document, so every
  SDK call reaching a `/documents/{document_id}` route must go through a
  handle with that id.
- **No code from strings, no prototype changes.** `Function`, `eval` and the
  async and generator function constructors throw, and the built-in
  prototypes (not `Error`'s: SDK errors set their own `name`) are frozen.

## Limits and isolation

| Limit | Default |
| --- | --- |
| Concurrent Deno executions per harness replica | 8 (public MCP: 4 more) |
| Additional queued executions | 16 (public MCP: 8 more) |
| Total execution lifetime, including queueing and API calls | 30 seconds |
| Program source | 64 KiB |
| Model-facing result (larger `data` is summarized; an unattended one fails) | 64 KiB |
| Child frame | 256 KiB |
| Combined program stdout/stderr | 2 MiB |
| Additional bounded SDK progress frames | 64 KiB |
| Regular / advisory progress events | 1024 each |
| Calls of one SDK operation (`Limits::max_calls_per_operation`); the next call stops the run with an error naming it | 200 (routine steps: 1000) |
| Unfinished at the deadline after 50+ calls of one operation | the run stops just before the deadline, naming it as a likely loop |
| V8 old-space target per child | 128 MiB; over it V8 aborts the child (SIGTRAP) and the run fails with `Limit`, saying it ran out of memory |
| CPU time per child (`Limits::max_cpu`, off by default) | the launcher stops it (direct: `prlimit`, SIGXCPU) |
| Scheduling (`Limits::background`, off by default) | a lower CPU share (direct: niceness 10) |

The launcher clears inherited environment variables and gives each process a
private scratch directory. Deno permits reads only there and network connections
only to its forwarder (and a module's proxy). Every run profile adds
`--jitless`. Remote and npm imports
(except a module's `npm:` imports, above), writes, environment access,
subprocesses, FFI, and system information are denied.
Timers, an attended program's workers and other sleep primitives throw an
error explaining that custom timers, including `Promise.race` deadline guards,
are unsupported. The host enforces the execution deadline (30 s by default in
ExecuteCode). Use bounded batches with `Promise.allSettled` to return successes
and failures before the deadline; it does not add a timeout. For checking back
later, use `macro.routines.create`. These restrictions steer agents and are not
a security boundary.
The trusted bootstrap dynamically imports generated `main.ts` so its module
reads are subject to the scratch read permission. Both static and dynamic imports
outside scratch are covered by real-runtime tests.

A short-lived normal user token arrives through the child's private stdin pipe;
it is not placed in argv, environment variables, or a credential file. The token
has the user's ordinary API permissions and expires independently of the child.
It is not revoked immediately when a process ends. Programs must not print or
return credentials. The supervisor redacts the exact run token from output and
errors to prevent accidental disclosure; this does not prevent deliberate encoded
disclosure by code that already holds the token. Direct SDK writes do not have per-call interactive approval.

Timeout, cancellation, a dropped caller, and harness shutdown kill and reap the
child before deleting scratch. API writes already accepted by a service may
complete afterward and must not be blindly retried. SDK operation events carry only an operation name, request identity and status.
They are bounded diagnostics, not proof of a committed action. Console output
and progress are program-authored and may be incomplete. W3C trace context and
`x-macro-code-execution: 1` are sent on every request to a configured service
origin, whatever credential the request carries. That header is how an API tells a program's
request from the person's, so in every run `fetch` is the only way out. Raw
sockets, listeners and servers (`Deno.connect`, `listen`, `serve` and the like),
WebSocket and EventSource, `Deno[Deno.internal]` and `process`'s
`getBuiltinModule` and `binding` are removed. The import map sends every Node
built-in to a module that throws, except a short list that neither connects,
starts processes nor loads other built-ins (`NODE_ALLOWED` in
`src/deno.rs`); a test fails when the pinned Deno lists a built-in the
map doesn't know.

Every run's `--allow-net` names only the SDK forwarder its launcher hands it
(and, with a module, the module's proxy). The program keeps the real hosts
for its links, its fetch sends their requests to the forwarder, and the
forwarder, outside the realm, sets the mark and the trace context (a child
of the run's span) on every request, dropping the ones the program set. It
follows no redirects and stops with the run.

With `DirectLauncher` Deno shares the calling process's host: the heap
setting does not hard-limit native memory, ArrayBuffers, or CPU, so it is for
local stacks and tests only. Deployed hosts run programs on the
code-execution service, in a bubblewrap sandbox with cgroup limits.

## Verification

The pinned runtime is required for the opt-in real Deno suite. From the repository
root inside Nix, with `SQLX_OFFLINE` unset:

```sh
just rust-test -p code_execution_outbound -- --include-ignored
```

The suite runs through `DirectLauncher` and covers actual SDK HTTP
authentication and concurrency, prebundled
Handlebars, TypeScript and plain JavaScript entry modules, type checking before
a run, filesystem/import/process/network
restrictions including redirects, output bounds, cancellation, deadlines,
backpressure, and cleanup, a gated run's backstop (`src/deno/test/backstop.rs`),
and a module's worker (`src/deno/test/module.rs`:
calls, npm imports, plain data, its network, permissions and limits; the npm
test needs the public registry). It makes no model-provider calls.

## Scope

Type-checks and runs a bounded TypeScript program in a fresh Deno process.
`DenoEnvironment<L: Launcher>` implements `code_execution_environment_core`'s
`ExecutionEnvironment` (`run` streams frames, `check` type-checks) and owns
the run's protocol: the bridge, token redaction, the gated run's audit, the
dry-run catalog, check diagnostics and egress. The `Launcher`
(`src/deno/launch.rs`) owns where the process runs: `DirectLauncher`
(`src/deno/direct.rs`) spawns it as a child of this process; the sandbox
crate's `BwrapLauncher` in bubblewrap. Both build Deno's argv with
`deno_argv` and its directory from `runtime_files`. `code_execution_core`
owns admission, cancellation and the protocol types. Session authentication, token issuance and execution storage
belong to `crates/ai/code_mode/agent_code_mode` and its composition root.

## Start here

- `README.md`: permissions, limits and the program contract.
- `../core/src/service.rs`: admission, the type check before a run, and
  cancellation.
- `../core/src/context.rs`: `CodeContext`, the type of an attended `main`'s
  argument; ambient, and also importable as a type from `@macro-inc/sdk`.
- `src/deno.rs`: the run's protocol (stdin context, frames, budgets,
  redaction, outcome) and the import map (`NODE_ALLOWED`, `NODE_BUILTINS`; blocked built-ins resolve to
  `deno/unavailable.mjs`).
- `src/deno/bootstrap.mjs`: program loading, unattended dry runs
  (a routine's entity knobs, marked `$entity`, reach `main` as SDK handles;
  its `subRoutines` ids become `{ spawn }` over `macro.routines.spawn`, and
  `inputs` defaults to `{}`),
  removing every way to the network but `fetch`, and final JSON protocol.
  Before building the program's client it installs the process's SDK
  policies: the per-operation call budget, diagnostics, and a search limit
  (`limitSearches`, `SEARCHES_IN_FLIGHT` = 4), so every client the program
  builds sends at most four searches at once and the rest wait in call order:
  the search cluster's few threads queue every user's search behind a
  program's burst, while one at a time pushes programs with dozens of searches
  past their deadline.
- `src/deno/check.rs`: type-checking TypeScript against the SDK.
- `src/deno/launch.rs`: the launcher seam, `deno_argv`, `runtime_files`,
  `write_check_types`; `src/deno/direct.rs`: the in-process launcher.
- `src/deno/egress.rs`, `module_egress.rs`, `npm_egress.rs`: the SDK
  forwarder, a module's proxy and a sandbox's npm tunnel, each served on the
  TCP or Unix listener the launcher hands over.
- `../core/src/operations.rs`: the generated operation catalog (labels, routes,
  read or write) and the SDK fingerprint.

## Boundaries

  Everything else depends on `code_execution_core`, so a runner edit rebuilds
  only this crate and the harness.

## Gotchas

The bundled public SDK makes ordinary HTTP requests. There is no tool-name
proxy or host-call bridge. Cancellation stops the process; it does not roll back
completed API writes. SDK and Handlebars bundles, the operation catalog and
the SDK's type declarations come from `crates/ai/code_mode/code_mode_assets`, generated from
the public SDK at build time by `packages/code-mode-sdk`. A POST that only reads
must be listed in the generator's `postReads`, or dry runs skip it.
The SDK adds `x-macro-sdk-verb` to each generated call from the hand-assigned
registry; the header is attached to that call's options before request dispatch.

Every request to an SDK origin carries `x-macro-code-execution: 1`, whatever
credential it carries. A program can drop it with a raw `fetch`, so a refusal
that must hold reads the credential's signed claims too: every code-mode
credential, public MCP's included, signs an agent or a routine
(`macro_authorization::is_program_run`), and the header never overrides a
signed claim. The calendar mutation routes demand the copy's `inbox` from
every program run; the calendar create route and the email send and schedule
routes refuse agent runs (`macro_authorization::is_agent_run`) unless the send
quotes the user's approval, so an owner routine step (signed `routine_id`, no
agent) sends and creates. The email sign-in and the MCP OAuth broker take no
credential, so the header is what refuses a program there.

A program reads Macro's own sign-in emails redacted (email and storage-service responses, `email_types::sign_in_email`), and GraphQL refuses it.

Every run reaches the hosts only through the SDK forwarder
(`src/deno/egress.rs`) served on the listener its launcher hands over
(`Launched::egress`): `--allow-net` names only its address. The child keeps the
real hosts, which the links it builds need, and its fetch sends a request to
a host's base to that service under the forwarder (`forwarder` in the child's
context, `http://<sdk_address>/<service>`). The forwarder sets the mark and
trace context itself, outside the realm, from the run's span, drops the ones
the program set, follows no redirects and records a `code_execution.egress`
span per request. It stops when the run ends, is cancelled or times out.

`RunEnvironment::endpoints` carries the SDK's hosts and the web app origin; the
host fills both with `code_execution_core::sdk_endpoints()`, which reads
`service_urls`. Leaving `webAppUrl` out of
`new Macro(...)` makes the SDK default to prod, so `webUrl()` links on dev and
local would point at macro.com.

`ExecutionService` checks every attended program before it takes a process
slot; one with type errors fails with `FailureCode::Compile` and the checker's
messages, and a busy or failed checker fails the run rather than running it
unchecked. Unattended (routine) programs are checked by their host as a whole
routine when saved, so their runs aren't checked again. Hosts call
`ProgramExecutor::check_program` before doing anything for a run (owner
approval, credentials), so a type error stops it there; that pass covers the
next run of the same source and `ContextShape`, which skips its own check
(`check = prechecked`).

The bootstrap bans timers before importing `main.ts`, and the import map points
node timer modules (and, in attended runs, worker modules) at `timers.mjs`; every
other built-in outside `NODE_ALLOWED` goes to `unavailable.mjs`. Bumping
`DENO_VERSION` means running `every_node_builtin_but_the_allowed_ones_is_unavailable`
and adding any new built-in to `NODE_BUILTINS`. The bundled SDK's only timer is
the SSE reconnect delay, so a reconnecting event stream fails the same way.
Keep both timer errors explicit about unsupported deadline guards, the host's
execution deadline, and bounded `Promise.allSettled` batches for partial results;
`Promise.allSettled` itself does not impose a timeout.

The bootstrap replaces a result's `data` larger than `Limits::max_result_bytes`
with an outline and preview, keeping `reviews`; the frame limit stays the backstop.
An unattended result is never summarized: later routine steps read it whole, so
one over the limit fails the run with a message saying so.

A promise that rejects before the program awaits or catches it would end Deno
with no frame; the bootstrap's `unhandledrejection` listener reports its reason
as the run's error instead, with how to avoid it and, as `stop()` does, a warning
that calls already started may have taken effect.

Every run's `Finished::usage` says how its process ended, and core records it
on the `code_execution.process` span: `process.exit_code` or `process.signal`,
`process.wall_ms`, `process.cpu_ms` and `process.peak_rss_kib`. The direct
launcher reads them from procfs (`src/deno/exit.rs`). Peak memory is `VmHWM`
sampled from procfs every 250 ms while the child runs, since it is gone
before the child's pipes close (a child that dies within one interval
shows only its startup peak); CPU time is read once more after they close.
A run the deadline, a cancellation or a protocol error cuts short records
the same fields with `process.killed = true` (its status is the runner's
kill). A child that ends on its own without exit code 0 after its terminal
frame logs one `Deno child ended abnormally` warning with the same fields.

## Checks

- `just rust-test -p code_execution_outbound --lib -- --include-ignored` from the
  repository root with Deno available; real-process tests exercise permissions
  and cleanup.
- `just rust-test -p code_execution_core` for admission and cancellation.
