# code_execution_sandbox

## What it is

`BwrapLauncher`, the code execution service's `Launcher`
(`code_execution_outbound::deno::launch`): every process is a fresh,
single-use bubblewrap sandbox; runs come from a warm pool of pre-booted ones.
Also `Capacity` (host admission), the vendored seccomp profile, `init`
(`code_sandbox_init`'s code) and `spawner` (`code_sandbox_spawner`'s: PID 1,
the only process with a capability, which starts every bwrap). Linux only; the harness never links it.
Design: [code execution](../../../../docs/architecture/code-execution.md).

## Checks

- `just rust-test -p code_execution_sandbox` (pure parts, seccomp probes)
- `just code-sandbox-test`: the real suite (pool, limits, escape probes) in a
  privileged container under the service's entrypoint

## Gotchas

- The spawner stays minimal and single-threaded: it starts only
  `/usr/bin/bwrap`, as a slot's uid, joined to a sandbox cgroup, and never
  writes an id map. Anything it does with its capabilities is attack
  surface for the whole host; add nothing to it that the service can do.
- Never reuse a sandbox: `finish` and `Drop` always tear down (kill the
  cgroup, reap bwrap, remove cgroup and sockets, then free the uid slot).
- Limits are attributed from cgroup counters, init's scratch report and the
  CPU watcher, never from Deno's exit code (`attribute`).
- Seccomp is moby's `default.json`, unchanged (`seccomp/README.md` pins it;
  a test checks the hash). Tighten in `TIGHTEN`, never edit the profile.
- Init forks Deno before it starts any thread; keep it that way (its
  `pre_exec` restricts Landlock and assumes a single-threaded copy).
- Run files must be plain names (`init::valid_file_name`); runtime files are
  read-only binds, so `start` must not resend them.
- Deno's Landlock ruleset applies before its exec, so `/sandbox/bin/deno`
  stays executable inside; nothing else is.
- A check's Deno cache starts from the read-only template the service warms
  at startup (`warm_check_cache`); init copies it into the sandbox's scratch.
  Never bind a writable host directory into a check except the one warm-up
  (`CheckCacheState::for_check` hands it out once).
