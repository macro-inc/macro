# Code execution

Code-mode programs (`ExecuteCode`, routine steps, permission-gated runs) are
attacker-controlled TypeScript. They run in Deno inside a single-use
bubblewrap sandbox on a separate service, `code_execution_service`, never in
the agent harness.

```
harness ─ ExecutionService (core: admission, precheck, deadlines)
          └ RemoteEnvironment ──mTLS gRPC 8449──▶ code_execution_service
                                                  └ Capacity (32 runs, 4+48 checks)
                                                    └ DenoEnvironment (frames, redaction, egress forwarders)
                                                      └ BwrapLauncher ─▶ bwrap ─▶ code_sandbox_init ─▶ deno
```

- Port: `ExecutionEnvironment` (`code_execution_environment_core`). Every
  call site (sessions' `ExecuteCode`, the public MCP, routine steps and their
  checks) holds only `Arc<dyn ExecutionEnvironment>`; the harness's
  composition root picks the adapter with
  `code_execution_environment_outbound::connect` (`Remote` by default,
  `InProcess` on a local stack with `CODE_EXECUTION_RUNNER=in_process`).
  Permission gating (`agent_code_mode_core::gate`) runs above the port, so
  it holds for either placement.
- Wire: `code_execution_rpc` (only `agent-harness-service` may call).
- Runtime: `DenoEnvironment` over a `Launcher` (`code_execution_outbound::deno`);
  `DirectLauncher` runs Deno on the host for local `in_process` runs only.
- Sandbox: `BwrapLauncher` (`crates/ai/code_mode/code_execution_sandbox`).
- Infra: `infra/stacks/code-execution-service` (plain EC2, Docker on the host).

## The host

The service runs in one privileged container with a private cgroup
namespace and a read-only root file system (tmpfs `/run` and `/tmp`). Its
entrypoint (`docker/code_execution_service/entrypoint.sh`, the only code with
privilege):

1. moves itself into `/service`, enables `cpu memory pids` for `/sandboxes`
   (aggregate `memory.max` = container limit less 1.5 GiB, `pids.max` 8192),
   hands `/sandboxes` and the root `cgroup.procs` to uid 10001 and makes
   `/run/code-execution`;
2. takes away what uid 0 could misuse, since a privileged container leaves
   it all writable and uid 0 there is host root: `/proc/sys` (except
   `/proc/sys/user`, which bwrap's `--disable-userns` writes for its own
   namespace), `/proc/sysrq-trigger`, `/proc/irq`, `/proc/bus` and all of
   `/sys` but the cgroup tree become read-only, and `/dev` becomes a tmpfs of
   only `null zero full random urandom tty`, so no block device is
   reachable. bwrap's `--proc` needs a procfs with nothing mounted over it
   (the kernel's `mount_too_revealing`), so a clean one is mounted first and
   buried under an empty read-only tmpfs no path reaches;
3. execs the sandbox spawner (`code_sandbox_spawner`) as PID 1, uid 10001,
   with only `CAP_SETUID` and `CAP_SETGID` (permitted, effective, ambient
   and bounding) and no-new-privs.

The spawner (`code_execution_sandbox::spawner`) is the only process with a
capability, and kept small: one single-threaded loop. It makes itself
undumpable (the service, the same uid, can't ptrace it or open its
`/proc/1/mem`), installs its own seccomp filter
(`code_execution_sandbox::confine::UidGuard`: `setresuid`/`setresgid` only
into the slot range 200000-200063, `setgroups` only to clear, the other
id-changing calls refused), and then:

- starts the service with no capability at all (permitted, effective,
  ambient and inheritable cleared), holding one end of a `SOCK_SEQPACKET`
  socket pair at fd 3;
- for each request on it (a slot's uid, bwrap's arguments, and six fds by
  `SCM_RIGHTS`: bwrap's stdio, the sandbox's `cgroup.procs`, the seccomp
  program, init's status pipe) forks a child that joins that cgroup, takes
  the slot's uid and gid with no groups, drops every capability and execs
  `/usr/bin/bwrap` with an empty environment, and answers with its pidfd.
  It refuses a uid outside the slots and a cgroup fd that isn't a sandbox's
  `cgroup.procs`, never writes an id map and never runs anything but bwrap;
- reaps every child as PID 1 (killing a sandbox's cgroup kills both of its
  bwraps, and the inner one is reparented to PID 1 when the outer dies
  first; unreaped, each would hold one of `/sandboxes`' pids for good), and
  passes SIGTERM to the service, exiting with it.

The service parses everything untrusted (frames and status lines from
sandboxes, the egress sockets' HTTP, gRPC), so it holds nothing to escalate
with. With `CAP_SETUID`/`CAP_SETGID` it could have mapped any host id but
root into a user namespace of its own (`200000 <host id> 1` in a child's
`uid_map` or `gid_map`, then taken uid or gid 200000, which a filter on
`setresuid`'s arguments allows): host gid 0, or another live sandbox's
uid. Without them it may map only its own ids. The startup self-test's
escalation probe tries exactly that (`map_host_root`, `map_root_group`,
`map_other_sandbox_uid`) alongside becoming root and writing root's files,
and every step must fail. The entrypoint's masks and the read-only root
are the layer under that.

The service holds nothing worth stealing: its own RPC leaf certificate, and
each run's 60-second token while it runs. The host's firewall drops IMDS for
every non-root uid and all traffic from the sandbox uids.

Admission (`Capacity`): at most 32 runs, fewer when `/sandboxes`'
`memory.max` can't hold that many at 512 MiB each (11 on a dev
c7i.xlarge). That counts runs only: up to 4 checks (1 GiB each) and the warm
pool share the same `memory.max`, so with all of them at their limits at
once the kernel can still OOM-kill a run for its neighbours' memory, which
then reads as the run's own memory limit. Rare (programs rarely sit at
their limit), not impossible.

## One sandbox

Each sandbox gets, before its first process exists:

- a uid slot: host uid and gid `200000 + n` (64 slots), so no sandbox can
  signal, trace or read another's processes or the service's;
- a cgroup `/sandboxes/sb-<uuid>` with its limits (below);
- for runs, a socket directory `/run/code-execution/sandboxes/<uuid>`
  (`sdk.sock`, and `module.sock`, `npm.sock` for module runs), its parent
  `0711` so a process outside can't list the others. The names aren't
  secret (bwrap's command line, world-readable in `/proc`, holds the uuid),
  so nothing may rely on them: the sockets carry no credentials.

Between fork and exec the child joins the cgroup, takes its uid and gid with
no groups, drops every capability and sets no-new-privs, then execs bwrap:

- new user (uid 1000 inside), pid, net (only `lo`), ipc, uts and cgroup
  namespaces; `--disable-userns`, `--cap-drop ALL`, `--die-with-parent`,
  `--new-session`, `--clearenv`;
- seccomp from fd 4: moby's default profile, vendored and pinned, evaluated
  for no capabilities on the native architecture, plus a tighten-only list
  (ptrace, process_vm_*, io_uring, bpf, keyctl, unshare, setns, mount
  family, personality, userfaultfd, perf_event_open; clone3 answers ENOSYS);
  other ABIs (int 0x80, x32) kill the process;
- a root of nothing but the library closure of Deno and init (from each
  binary's own loader, `ld.so --list`), Deno and init under `/sandbox/bin`,
  `/proc`, a minimal `/dev`, and the run directory: a size-capped tmpfs at
  `/sandbox/run` holding the profile's runtime files read-only. The root is
  remounted read-only.

Landlock is required: outside a local stack the startup self-test fails on a
kernel whose Landlock ABI is below 6, the ABI the rulesets ask for
(`init::REQUIRED_LANDLOCK_ABI`; AL2023's 6.12 kernel has it). A local stack
only warns.

`code_sandbox_init` (pid 2) binds `127.0.0.1:18080` (SDK), `18081` (module
proxy) and `18082` (npm) and relays each connection to its socket: the only
way out. It restricts itself with Landlock, then forks Deno under a stricter
ruleset (read the run directory, `/proc` and the libraries, write only
`/sandbox/run/{cache,tmp,home}`, TCP connect only to the relay ports, bind
nothing, scoped abstract sockets and signals). It writes the run's files,
pipes the context line to Deno's stdin, and reports `ready`, then Deno's exit
and the tmpfs's usage, on fd 3, which Deno never sees. Deno keeps today's
permission flags plus `--jitless`, and its stdout and stderr go straight to
the service.

| Profile | memory.max | pids.max | cpu.max | cpu.weight | scratch |
|---|---|---|---|---|---|
| Attended / Unattended | 512 MiB | 128 | 1 CPU | 100 (20 background) | 64 MiB |
| AttendedWithModule | 768 MiB | 128 | 1 CPU | 100 | 256 MiB |
| Check | 1 GiB | 128 | 2 CPUs | 100 | 64 MiB |

Swap is 0 and `memory.oom.group` 1. The tmpfs is charged to the sandbox's
memory. A run's `max_cpu` (routines) is watched from `cpu.stat` every 250 ms
and ends in `cgroup.kill`. The limit a run hit comes from what the service
observed: `memory.events oom_kill` or V8's heap SIGTRAP → memory, the CPU
watcher → CPU, `pids.events max` → pids, a failed run whose tmpfs was within
8 MiB of its cap → scratch. A program's exit code never decides it.

## The pool

Per profile (Attended 8, Unattended 2, none for module runs and checks), the
launcher keeps sandboxes booted with Deno already loading `bootstrap.mjs`
and blocked on its stdin (the bootstrap reads its context before it imports
the program). A launch takes one and boots a replacement; an empty pool boots
one cold (`warm=false`). Checks always boot cold: their argv names their
files. Members older than ten minutes, or whose bwrap exited or cgroup
emptied (checked when one is taken and each maintenance round), are
replaced. A warm boot that fails is torn down like any sandbox.
After every run the sandbox is torn down; nothing is reused.

## The check cache

A cold `deno check` pays for an empty `DENO_DIR` on every check. At startup,
before the self-test and before serving, the service runs one warm-up check
(`code_execution_core::warmup_check_request`, laid out exactly like a real
one) in an ordinary check sandbox whose `/sandbox/run/cache` is a fresh host
directory, the only check ever given a writable host directory. The service
copies what Deno cached into `/run/code-execution/check-cache` (its own,
0644/0755) and closes the warm-up directory off. Every later check gets that
template read-only at `/sandbox/check-cache`, and init (`--seed-cache`)
copies it into the check's own scratch before Deno starts: checks start warm,
and what one writes no other reads. If the warm-up fails, checks run cold.
Span: `code_execution.check_cache.warm` (`bytes`, `outcome`).

## Startup self-test

Before `/health` turns 200, the service runs a probe with `--allow-all` in a
real sandbox: IMDS, the internet, the service's port, `unshare(CLONE_NEWUSER)`,
writing outside the scratch directory and reading the host's `/etc` must all
fail, and the sandbox cgroup's `memory.max` must be set. The service then
probes itself (`confine::escalation_probe`, on a thread of its own): becoming
uid 0, joining the `disk` group, opening `/proc/sys/kernel/core_pattern`,
`/proc/sysrq-trigger`, `/sys/kernel/uevent_helper` or the entrypoint for
writing, opening any block device and creating a file under `/app` must all
fail. Otherwise it exits.

## Telemetry

Spans: `code_execution.sandbox.acquire` (`warm`, `wait_ms`),
`code_execution.sandbox.process` (`process.*`, `cgroup.oom_kill`,
`limit_hit`, `landlock_abi`), and the pool's `code_execution.sandbox.refill`
and `code_execution.sandbox.maintain`. They sit under the run's
`code_execution.service.run`, itself a child of the harness's span.
