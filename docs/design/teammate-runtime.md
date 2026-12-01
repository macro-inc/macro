# Teammate runtime: an agent teammate on its owner's machine

Train step 33; the spec is "Spec: Teammates on the owner's machine". An
owner can host an agent teammate on a machine of their own that runs
macrod, instead of on a Macro computer. There the teammate always runs in
the **teammate runtime container**: a Nix-built OCI image of the same
closure as a Macro computer's agent (`nix/macro-box/_agent-closure.nix`,
`_teammate-image.nix`), run by macrod with fixed, hardened flags. It never
runs as a bare host process and never mounts the host's home or an engine
socket.

## How it works

```
service (the replica holding the machine's macrod socket)
  release target for the machine: {image release, runtime release}
  -- RunTeammate {install, generation, delivery, image, runtime, agent.env} -->
macrod (crates/coding_agent_worker/src/teammate)
  engine check (Docker or Podman) -> download the image release's archive,
  check its SHA-256, load it, check the loaded id -> holder + guard + readback
  -> docker run (flags below)
  <-- TeammateStatus {downloading | starting | running | restarting |
                      rolledBack | stopped | failed}
container: the agent's desktop, then start-agent run (the same boot as a
Macro computer's unit) -> the runtime -> POST /team_agents/me/online
```

- **Image releases, not tags.** `RunTeammate` names an image release: its
  semver, a short-lived presigned HTTPS URL of its zstd `docker save`
  archive, the archive's SHA-256 and the image id the load must give.
  macrod downloads it to `~/.macrod/teammates/images/` (a file of its own
  per download, capped in size, removed however the fetch ends), checks the
  digest, decompresses it (capped), loads it and refuses it unless the
  engine reports that id. A loaded image is found by id and never fetched
  again. The URL is a credential until it expires: it is never logged and
  never kept in `install.json`.
- **One boot plan.** Rolling the code back after failed boots is
  `start-agent`'s, in the container as on a Macro computer. macrod reads the
  container's exit code and passes it to the next container as
  `TEAMMATE_PREVIOUS_EXIT`; the image's entrypoint counts it with
  `agent-stopped`, as systemd's `ExecStopPost` does on a Macro computer, so
  a container killed outright is still counted once. macrod interprets exit
  codes in one place (`src/teammate/lifecycle/exit.rs`): 0 stopped, 75
  restart after a land, 78 a bad setting (backoff), 79 the code needs a
  newer runtime (down until a new image), anything else a crash (backoff 2
  to 60 s, with a start-rate cap).
- **Image updates.** A new image release is a new generation: macrod runs
  it for a 120 s trial and goes back to the image the install ran before
  when it fails (`lifecycle/replacement.rs`), reporting `rolledBack`.
- **The brain** goes through Macro's gateway with the agent's own key, as
  on a Macro computer; there is no provider sign-in on the machine. The
  runtime's `HARNESSD_STATE_DIRECTORY` is an empty, read-only directory of
  the image.
- **Addresses** are each environment's public service URLs, the same ones
  a Macro computer's agent gets.
- **One engine while agents run.** While installs are kept, the engine
  check only re-checks the engine they run on, so a probe never moves a
  running agent's commands to another engine.

## The container

macrod runs the container with exactly these flags:

```
docker run --detach --name macro-teammate-<install>
  --user 1000:1000 --read-only --cap-drop=ALL --security-opt=no-new-privileges
  --security-opt seccomp=<macrod's teammate profile>
  --pids-limit 512 --memory 4g --cpus 2 --shm-size 1g
  --tmpfs /tmp --tmpfs /run/teammate-runtime
  --network container:<holder id>
  --mount type=volume,src=macro-teammate-<install>,dst=/teammate
  --mount type=bind,src=<macrod state>/teammates/<install>/agent.env,dst=/run/teammate/agent.env,readonly
  --label macro.teammate.install=<install> --label macro.teammate.generation=<n>
  --label macro.teammate.delivery=<n>
  --restart no
  <image id>
```

None of the following are used:

- `--privileged`, `--device`, or published ports (`-p`);
- host network, pid or ipc namespaces;
- binds of the host's home or of any engine socket.

The engine's own AppArmor or SELinux profile stays on. `--restart no`,
because macrod alone decides when to start the container again.

- **seccomp and the inner sandboxes.** muppet hides the credentials file
  from Claude Code and capability scripts with bubblewrap
  (`startup.ts` `hiding`). Chromium sandboxes its renderers. Both work inside
  an unprivileged user namespace, and Docker's default seccomp profile blocks
  what they need when the container lacks the matching capabilities:
  - `unshare` with `CLONE_NEWUSER`;
  - `clone` with namespace flags (Chromium's zygote forks renderers with
    `CLONE_NEWPID|CLONE_NEWNET` inside its user namespace);
  - `mount`, `umount2` and `pivot_root` (bubblewrap);
  - `chroot` (Chromium).

  macrod ships one profile, `nix/macro-box/files/teammate-seccomp.json`,
  built into macrod: Docker's default plus `clone` with any flags,
  `unshare` when the flags include `CLONE_NEWUSER` (other flags may come with it; the kernel still checks their capabilities inside the new namespace), `mount`/`umount2`/`pivot_root` and
  `chroot`, each allowed only where the default would allow it with the
  capability. With no capabilities, the kernel still refuses all of these
  outside a user namespace the process created itself (checked: `unshare -n`
  fails with `EPERM`). The inner sandboxes stay on, and `--no-sandbox` and
  `seccomp=unconfined` are never used.

  The trade-off: unprivileged user namespaces are kernel attack surface
  that Docker's default profile avoids. They are allowed here because they
  buy the bubblewrap credential hiding and Chromium's renderer sandbox.

  Ubuntu 24 and later restrict user namespaces through AppArmor too. There,
  the engine check probes for a user namespace inside a throwaway container,
  reports `innerSandboxUnavailable` when it can't make one, and the machine
  is not eligible.
- **The credentials file** lives in `<macrod state>/teammates/<install>/`,
  a 0700 directory owned by macrod's user. The file is 0644, so uid 1000
  inside the container can read it under any uid mapping; the 0700
  directory is what keeps other host users out. It is written whole, by
  rename, on every new generation (the container is recreated, which
  picks up the new file), and deleted on stop. On Docker Desktop
  (macOS, Windows) it reaches the engine's Linux VM through the Desktop
  file share.
- **Rootful Docker** is allowed and reported (`rootless: false`). The agent
  is uid 1000 with no capabilities either way, but the docs recommend
  rootless Docker or Podman.


## Network

Each install gets its own user-defined bridge network,
`macro-teammate-<install>`, which macrod creates with the container and
deletes with it. Two teammates on one machine therefore can't reach each
other. No ports are published, so Xvnc `:1` (127.0.0.1:5901) and Chromium's
CDP (127.0.0.1:9223) are reachable only from inside the container's own
network namespace. The host and the LAN can't reach them.

The teammate needs the internet: Macro, the model gateway, git, and the web
for its browser. It must not reach the machine it runs on, the owner's
network, a cloud VM's metadata service, or another teammate. Neither engine
stops that by itself. Measured on a cloud VM (method and numbers in
`docs/design/teammate-runtime-measurements.md`), from Docker's bridge, from
pasta (the network rootless Podman uses) and from pasta with
`--no-map-gw`, a TCP connect reached:

- the cloud metadata address `169.254.169.254:80`;
- the network's gateway (its DNS port).

**So macrod enforces egress itself, the same way on both engines** (status:
being built; results in the *Test log*). The rules live in the install's own
network namespace, never in the host's firewall:

1. **Holder.** `macro-teammate-<install>-net` owns the network namespace: the
   pinned image running `sleep` as uid 1000 with every capability dropped, on
   the install's bridge network.
2. **Guard.** A one-shot container from the same image joins the holder's
   namespace with `NET_ADMIN` only (uid 0, every other capability dropped).
   It mounts nothing, loads the ruleset macrod passes on stdin, and exits.
3. **Teammate.** It joins the holder's namespace (`--network
   container:<holder>`) with no `NET_ADMIN` or `NET_RAW`, so it can't change
   the rules. A restart reuses the holder. If the holder dies, the teammate
   has no network: it fails closed.

Before every teammate start, including after adopting a running container,
macrod reads its table back (`nft -j list table inet macro_teammate`, normalized; drops in any base chain are final, so other tables can't loosen it) and compares
it with the one it rendered. If the rules are missing, changed or can't be
applied, the start is refused with `failed:
networkIsolationUnavailable`; it never falls back to an open network. A
host with no default (or split default) route, v4 or v6, has only routes
to networks the rules drop, so the agent would run and reach nothing,
Macro included: its start is refused with `failed: egressBlocked`
instead. An adoption isn't checked for routes: a running agent whose
rules read back intact keeps running while the host is offline. Either
refusal is tried again with the restart backoff five times (about 30 seconds), then
the agent is parked: the service shows `failed` with the reason while
macrod keeps trying, waits doubling from 1 to 10 minutes, and starts it
on the first try that passes (an engine back up, a VPN reconnected). A
dockerd, firewalld or host iptables reload doesn't touch rules inside a
container's namespace. A holder that exits counts as a teammate crash, and recovery runs holder,
guard, then teammate. A stop removes the holder and the network with the
install.

The agent starts only after the guard has exited and macrod has read the
rules back and found them as rendered; the holder's networks are attached
before it starts. So the agent never runs without its network or its rules,
and macrod doesn't poll for readiness. A slow first connection after a start
costs the runtime one retry: its streams retry with backoff (an agent that
starts while Macro or the network is unreachable stays up and retries).

The ruleset filters each connection by its destination, after DNS, for TCP,
UDP and ICMP alike:

- **Allowed:** the container's own loopback, replies, DNS (port 53) to the
  engine's resolver and the exact upstream resolvers it forwards to, and
  every public address.
- **Dropped:** the host's own addresses, its on-link prefixes (IPv4 and
  IPv6, so a LAN on public or global addresses is covered) and its gateway,
  read from the host's interfaces and routes at every teammate start (an
  interface that comes up later is covered from the next start). Every
  route's destination is dropped except the default and a VPN's split
  defaults (IPv4 `/0` and `/1`, IPv6 up to `/3`), which are the internet; IPv4 0/8, 10/8, 100.64/10 (CGNAT and tailnets), 127/8 off
  loopback, 169.254/16 (link-local and metadata), 172.16/12, 192.0.0/24,
  192.168/16, 198.18/15, multicast and reserved; IPv6 `::1` off loopback,
  `::ffff:0:0/96` (v4-mapped), the NAT64 prefixes, `fc00::/7` (ULA,
  including `fd00:ec2::254`), `fe80::/10` and multicast.
- **Exceptions:** only the owner's explicit entries in macrod's config,
  each a network and its TCP ports:

  ```toml
  [[teammates.allow]]
  network = "10.20.0.5/32"
  ports = [8101]
  ```

  macrod rejects `/0`, loopback, anything overlapping the metadata ranges,
  and an entry without ports, when it starts.

Because the filter sees the connection, not the lookup, DNS rebinding, a
redirect, a proxy `CONNECT` to a private target and odd IP spellings all end
in a dropped connect.

What the rules don't cover:

- **Facts from the start.** macrod reads the host's addresses, prefixes,
  routes and engine networks when a teammate starts. An interface, a route
  or an engine network on a public subnet that appears later is covered only
  from that teammate's next start.
- **The LAN resolver's DNS port.** When the engine forwards DNS to a resolver
  on the LAN (a home router, say), port 53 on that one address is reachable
  from the agent, as DNS needs. Nothing else on that address is.
- **Macro reached through a specific route.** A host that reaches Macro only
  through a narrower route (a VPN that routes just Macro's addresses, with no
  default or split default) has that route's network dropped like any other,
  so the agent can't reach Macro. It isn't reported as `egressBlocked`, which
  covers only a host with no route to the internet at all; the agent shows
  as offline.

macrod picks the engine with `[teammates] engine = "auto" | "docker" |
"podman"`. `auto` tries Docker, then Podman, and takes the first whose
isolation probe passes. The host report names the engine, and a machine
where no engine can enforce the rules reports `networkIsolationUnavailable`,
so the Invite form shows it disabled with that reason.

There is no switch for a developer's local stack: it is reached the same
way, by naming its published address and ports in `[[teammates.allow]]`.

## Lifecycle on the machine

- **macrod restarts, or the host reboots.** On start, macrod reads its
  install store and finds each container by its label. One that is still
  running is adopted, never recreated. A container that is gone, or exited
  while macrod was down, is started again.
- **Unpaired or removed machine.** One window covers every path that
  sends macrod's harness credentials: the runtime dial (a 401 or 403) and
  the bound-agent check the trigger stream makes every 10 seconds and at
  each reopen (a 401). When they are refused, and refused again 10 to 60
  seconds after the first refusal with no harness call accepted between,
  macrod stops every teammate it runs and its holder, with 10 seconds'
  grace (the agent's key went with the machine's). It keeps the volumes
  and the kept install, records why, and reports `stopped`. Any accepted
  call ends that path's refusal; once no path is refused, the agents run
  again (the service stops any it no longer wants there). A dial an edge
  keeps refusing isn't cleared by the stream's calls, so the agents stop
  once and stay down until a dial is accepted. An auth outage ends by
  itself, without a restart: within about 10 seconds of its end (the next
  bound-agent check) when only the stream was refused, and at the next
  runtime redial when the dial was too (within a minute, or 8 to 12 once
  it had been refused for 10); a refusal later than 60 seconds starts the window
  over, so blips far apart never add up. From the unpair the stop takes up
  to about 40 seconds: up to 10 to notice, a second refusal 10 to 20 later
  (the stream's reopen backoff), then the grace. A refused runtime dial is
  redialed 1 second doubling to a minute apart, and every 8 to 12 minutes
  once the refusal has lasted 10; an unpaired machine is never accepted, so its
  agents stay down. A runtime supervisor that ends (a client error it
  doesn't redial) takes its dial's refusal with it, so the stream's next
  accepted call runs the agents. A stop the service asked for is never undone.
- **Crash loop.** Failed exits (not 0, not 75) restart with a backoff from
  2 to 60 seconds, for as long as they keep failing; macrod never gives up
  on a generation by itself. `crashLoop` is only the reason an image update
  rolls back, when the new image's container doesn't stay up. An exit is
  counted only
  against the container with the current delivery's label, so a container
  being replaced never counts against the new one.
- **Logs**: `macrod teammate logs <install>` (the engine's logs for the
  container), and `macrod teammate list`.


## Not yet

- Runtime releases applied in place in the container's volume with the
  runtime updater's contract (fence, drain, switch, ready, else roll back):
  `RunTeammate` carries the runtime release and macrod keeps it; applying it
  is a follow-up.
- macOS, Windows and arm64 hosts: detected and reported unsupported.
