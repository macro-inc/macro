# nix/macro-box

## What it is

The Macro computer guest: a NixOS configuration with macrod, harnessd, Claude Code,
herdr, Chromium on Xvnc + Openbox, Docker and nix-ld. It ships as a
Firecracker microVM image (restored from a golden snapshot) and a Docker
image with systemd as PID 1 (for the dev-only DockerFleet).

## How it works

- `_guest.nix` is the whole machine as one NixOS module: users, the macrod
  units, the desktop user services, `/etc/skel`, Claude Code settings,
  packages, Docker, nix-ld and envfs. Options under `macro.box` take macrod
  and harnessd (required), Claude Code, the ACP adapter, chrome-devtools-mcp and the
  enrollment source.
- `_container.nix` is the same guest with `boot.isContainer`, enrollment
  from `file:/run/macro/enrollment.json`, and no networkd or resolved (Docker
  owns the network); `dockerTools.buildLayeredImage` packs it with the system's
  `init` as the entrypoint.
- `_firecracker.nix` is the guest as a Firecracker microVM: a kernel with
  everything built in and no modules (`kernel/firecracker-x86_64.config`:
  Firecracker's CI microVM config plus `kernel/macro-box.fragment` for
  Docker, the nix sandbox, envfs and the firewall), booted as `vmlinux` with
  no initrd (stage 2 remounts `/dev/vda`
  read-write), and `make-disk-image` with no partition table for the root.
  `_firecracker-restore.nix` is its restore contract, below; it is separate
  so the NixOS test runs it in QEMU.
- `macro-box.nix` is the flake-parts module: `nixosConfigurations.macro-box`
  (the container guest), the packages below, and the checks.
- `_claude-agent-acp.nix` builds the Claude Code ACP adapter from
  `claude-agent-acp/package-lock.json` (without the SDK's per-platform Claude
  binaries); tmpfiles link it where macrod installs adapters,
  `~macro/.macrod/adapters/<package>@<version>`, so macrod never runs npm.
- `_agent-inbox.nix` (imported by `_guest.nix`, option `macro.box.role`) is
  how an agent's environment reaches every backend's guest: the inbox
  `/run/macro-agent-inbox` and `macro-agent-apply.path`/`.service`, below.
- `_agent.nix` (imported by `_guest.nix`, options `macro.box.agent.*`) runs
  the agent teammate: `packages/starter-agent`, which imports
  `@macro-inc/teammate`, on `packages/muppet`.
  `_agent-runtime.nix` builds its `node_modules` from `packages/teammate`'s
  own `bun.lock` (one fixed-output fetch), with `@macro-inc/teammate`,
  `@macro-inc/muppet` and `@macro-inc/observability` (TypeScript source) and
  `@macro-inc/sdk` (built against those packages) beside them. It is two
  halves laid over each other: `passthru.base` (the packages and the built
  SDK) and `passthru.sources` (the TypeScript, `bun.lock` and
  `template.json`), which share no path; `files/agent-runtime-prewarm` then
  fills `transpiler-cache` with `passthru.agentBun`. `run_local --computers
  docker` builds the halves and does both outside the store (`xtask_local`'s
  `teammate_runtime.rs`), so a TypeScript edit makes a local release in
  seconds; keep both overlays a plain union. Evaluation
  fails when the teammate's `muppetApi` exceeds muppet's `apiLevel`; that
  is the teammate's compatibility check, since both ship in one runtime.
  That is `.#macro-agent-runtime`, which `main` releases; the image does not
  carry it. `macro.box.agent.runtime` defaults to `_image-runtime.nix`: the
  published release `image-runtime.json` pins, as its own commit's
  `.#macro-agent-runtime` (see the image runtime pin below), so a change to
  the teammate packages never changes an image. Newer runtimes reach a
  teammate only through the release rollout.
  `start-agent`'s and the updater's `muppetApi` checks read the agent
  repository's own `package.json`, which the thin starter leaves without
  one (level 0); checking the repository's `teammate` version against the
  runtime's is the semver rollout's job. The runtime also supplies the starter
  dependency manifest for service-only compatibility checks. The
  `macro-agent-runtime-update` root helper downloads bundles only from the
  runtime bucket the enrollment named (`/var/lib/macrod/runtime-bucket-url`,
  written by `macrod enroll`; without one, the deployed S3 bucket), with
  curl limited to that origin's scheme, so only a local stack's LocalStack
  is plain http. An image runtime that ships `identity`
  (`<sourceSha>:<digest>`, a pinned published release) answers a plain update
  to that release as already ready, without a download or restart. It
  stages immutable bundles and
  keeps the atomic selection and recovery journal in `/home/.macro-agent-runtime`.
  The ordered boot unit reconciles interruptions before the agent starts
  and resets the selection when the system image changes. Inspection uses
  the running agent's mount namespace and a root-owned Git metadata view
  with isolated configuration. The controller checks the guest journal
  before accepting a terminal result. The updater prints
  `macro-agent-runtime-from=<version|image>` and
  `macro-agent-runtime-phase=<phase>:start|end` lines for the controller's
  phase spans; its `macro-agent-runtime-result=` line stays last: 0
  applied, 1 refused, 2 rolled back, 3 rollback failed, 5 busy (the drain
  timed out, or a restart, land or commit is in progress: retried later),
  6 incompatible (the repository's behavior fails
  the bundle's revision checks). 5 and 6 come before the swap and change
  nothing; the submit unit's `SuccessExitStatus` lists every terminal code.
  The launcher preloads Muppet's `host/maintenance.ts` when present in the
  selected runtime. The starter's optional bridge calls into it after
  `markHealthy` and registers detached work. Earlier images and agent repos
  can still boot, and the updater requires the current invocation's
  bridge receipt before it sets a fence.
  See the [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).
  `_computer-use-linux.nix` builds computer-use-linux (MIT) from source at a
  pinned release.
- `macro-agent-people` (`files/agent-people`, on the agent images' PATH)
  is the owner's view of who the agent knows (the teammate's
  `behavior/capabilities/people/DESIGN.md`, "The owner's view"). The
  harness runs it as `macro` through the fleet's exec, with one JSON
  request line on stdin. It runs the selected runtime's
  `node_modules/@macro-inc/teammate/people-view.ts` (the `current` bundle,
  else the image's, as `start-agent` picks) under the agent's Bun on
  `~macro/agent/workspace/state/private/people`, outside the agent's
  sandbox, so nothing the agent can write runs: a cleared environment, the
  root-owned runtime directory as its working directory, a fresh empty
  `HOME`, the runtime's own transpiler cache (or none), no auto-install,
  never the agent's repository, `node_modules` overlay or cache. Exit codes:
  the script's (0 answered, 2 a request it can't read), 3 when the runtime
  has no `people-view.ts` (the harness answers outdated, as it does for 127
  on an image without the program), 1 on a broken selection.
- `_home.nix` gives a teammate its own tools with Home Manager, native: the
  `home-manager` CLI, and a flake registry (`flake-registry`, the one Nix
  resolves a flake's inputs through; never downloaded) of `nixpkgs` (the image's),
  `home-manager` (the `home-manager` input, pinned to a commit of the nixpkgs
  lock's day; evaluation fails when its release differs from nixpkgs') and
  `macro-base` (`_macro-base/`: Macro's defaults, whose home it is, all
  overridable, with `settings.json` from the image). The teammate's brain
  holds `home/flake.nix` and `home/home.nix` (seeded by
  `packages/starter-agent` and brain migration 07, with `flake.lock`
  gitignored so every switch locks to the running image) and runs
  `home-manager switch --flake ~/workspace/home` itself through the nix
  daemon (the `home-manager` guide in `packages/teammate`). Generations and
  the profile live in its home (`~/.local/state/nix/profiles`), on the data
  disk; the agent unit's PATH ends with `~/.nix-profile/bin`, so what it
  installs never shadows the image's tools. `macro-home-activate` (in the
  agent sandbox, wanted by `macro-agent.target` and the agent) runs
  `files/home-activate` once per boot: it activates the newest generation
  again when its store path is valid (a reboot) and otherwise builds
  nothing (an image update replaced the store), writing `none`, `active`
  or `needs-switch` to `~/.local/state/macro-home/status`; the next switch
  builds against the new image. `min-free`/`max-free` collect garbage
  during a build that would fill the store's disk. Nothing restricts what
  it installs.
- `files/` holds the enrollment probe script, the agent's `start-agent`,
  `agent-stopped`, `git-credential-agent`, the browser network's
  `agent-browser-net`, `agent-browser`, `agent-browser-check`,
  `agent-browser-switch`, `agent-browser-apply`, `agent-browser-common`
  (their shared writes, failure categories and jq definitions) and
  `agent-browser-probe`, the VM test's git server and
  computer-use client, and `/etc/claude-code/CLAUDE.md`;
  `skills/` is copied into `/etc/skel/.claude/skills` and macro's home.
- herdr is built from the `herdr` flake input (`github:herdrdev/herdr/v<version>`)
  with its own `nix/package.nix`, and its official skill
  (`skills/herdr/SKILL.md`, Apache-2.0, with `LICENSE` beside it) comes from
  the same source. Evaluation fails when the input's tag differs from the
  version in its `Cargo.toml`. herdr sets `HERDR_ENV=1` in its panes, which
  the skill requires. To upgrade, change the tag in `flake.nix` and run
  `nix flake lock --update-input herdr`.

## Outputs

- `.#macro-box-docker` is a `streamLayeredImage` script:
  `$(nix build --no-link --print-out-paths .#macro-box-docker) | docker load`
  → `macro-box:latest`.
- `.#macro-box-agent-docker` streams `macro-box-agent:latest` the same way: an agent
  teammate's computer, the same guest with `macro.box.agentMode = true`
  (macro has no sudo and no docker). The fleet picks it for a computer with
  an agent.
- Every image takes macrod and harnessd from `.#macro-box-macrod` and
  `.#macro-box-harnessd` (`nix/cloud-storage.nix`): release builds in a
  workspace pruned to their closure in `.github/workspace-dep-closures.json`
  (`nix-support/pruned-cargo-workspace.nix`: those members without
  dev-dependencies, the Cargo.lock packages they reach, workspace-hack cut to
  those packages). Their third-party deps rebuild only when a guest manifest,
  a package they lock, or workspace-hack's features for one of those packages
  change, so dependency bumps elsewhere (and web changes) reuse them. A new
  workspace crate in the closure must be in the closure map, or evaluation
  fails naming it. The desktop app's sidecar keeps `.#macrod` (`tauri-desktop.nix`).
  A local stack builds both Docker images only with `run_local --computers docker`.
- `nix build .#macro-box-firecracker` → `result/{vmlinux,rootfs.ext4,boot_args}`
  (`nixosConfigurations.macro-box-firecracker`). `boot_args` has no `root=`:
  the rootfs is the read-write root drive (`is_root_device`), copied per VM.
  `boot_args` turns the serial port off (`8250.nr_uarts=0`: a guest could
  flood the host's log); `macro.box.firecracker.serialConsole = true` gives a
  console on ttyS0 for debugging an image by hand.
- `nix build .#macro-box-claude-code` → the pinned model-compatible Claude Code.
- `nix build .#macro-box-harnessd` → the harnessd binary (and
  `.#macro-box-macrod` → macrod) the images bake in.
- `nix build .#macro-box-claude-agent-acp` → the ACP adapter npm prefix.
- `nix build .#macro-agent-runtime` → this tree's agent `node_modules`, the
  `bun.lock` it was installed from, and `transpiler-cache` (what `main`
  releases; not what the images carry): Bun's output for the large files the
  runtime's start (and its script checker's TypeScript) loads, built with the
  agent's Bun (`_agent-bun.nix`) by loading the start, which must stop at
  exit 78 without a workspace. `start-agent` points
  `BUN_RUNTIME_TRANSPILER_CACHE_PATH` at the selected runtime's, so a first
  start doesn't transpile them, and exits 78 if the runtime has none.
- `nix build .#macro-box-computer-use-linux` → the computer-use MCP server.
- `nix build .#nixosConfigurations.macro-box.config.system.build.toplevel` →
  the system closure, without packing the image.

## Contract with macrod and the computers control plane

- `macrod-enroll.service` (oneshot, root, `Before=macrod.service`) runs on
  every boot: `macrod enroll --from $MACRO_ENROLL_FROM --config
  /home/macro/.macrod/macrod.toml`. `macro.box.enrollFrom` sets the source
  (`mmds` or `file:<path>`; no default). The marker `/var/lib/macrod/enrolled` holds
  `<computer id>\n<generation>`; a newer generation re-enrolls, and no source
  with a marker means already enrolled. `check-enrollment-source` runs first:
  it fails with a reason when there is no source and no marker, and passes
  when the marker
  exists, leaving the decision to `macrod enroll`. Enroll
  writes only `macrod.toml` (owned by `macro`), the credential and the
  marker; it installs no units (`/etc/systemd/system` is read-only on
  NixOS). It restarts on failure every 10 s with no start limit, and its
  `ExecStartPost` starts macrod, so a retry that succeeds after boot still
  does. `OnSuccess=` would never fire: with `RemainAfterExit` the unit stays
  active.
- `macrod.service` runs `macrod service` as `macro` (Claude Code refuses
  permission bypass as root), workspace `/home/macro/work`, after
  `macrod-enroll.service`, which it `Wants` (not `Requires`, so a failed first
  attempt does not fail it) and whose marker it needs
  (`ConditionPathExists`). It restarts after 1 s, backing off to 30 s, and
  never hits a start limit.
- One agent per computer. With an agent, `macro-agent-apply` installs
  `/var/lib/macrod/agent.env` (KEY=VALUE, one line each, 0600, owned by
  `macro`) from what macrod received over its socket, and rewrites it when a
  new one arrives; without one the file is absent.
  `macro-agent.path` (`PathChanged` on it and on the runtime's restart
  marker `~macro/agent/.restart`) restarts `macro-agent.service`, so
  writing, rewriting or removing the file starts, restarts or stops the
  agent (`ConditionPathExists`). `start-agent` exports the file's
  `OTEL_EXPORTER_OTLP_ENDPOINT` (telemetry, not a credential) to the runtime,
  with `OTEL_EXPORTER_OTLP_HEADERS=x-macro-computer-id=<MACRO_COMPUTER_ID>`
  (unauthenticated, so the analytics proxy ignores it until the id is signed),
  and with it the file's `OTEL_DEPLOYMENT_ENVIRONMENT` (`[a-z]{1,16}`, else
  left out); everything else stays a credential. `macro-agent-apply` also installs the
  setup traceparent macrod staged (`setup-traceparent` in the inbox) once, as
  `/run/macrod/agent-traceparent` (root, 0644, at most 128 bytes; a failure
  never stops the environment's install), and `start-agent` exports it as
  `MACRO_SETUP_TRACEPARENT` for the first start only (it records the one used
  in `~macro/agent/state/setup-traceparent`). It exports
  `MACRO_COMPUTER_IMAGE` from `/run/macro/image` when that holds a valid
  image name (the runtime tags its spans `computer.image`). It times its own steps and
  passes them as `MACRO_LAUNCH_TIMINGS`, which the runtime exports as
  `agent.launch.*` spans (the script has no exporter).
- `macrod.service` loads `/var/lib/macrod/telemetry.env` (written by
  `macrod enroll` from the enrollment's telemetry intake) when present, so
  macrod's setup spans export there.
- The agent's units exist only with `macro.box.agentMode` (the
  `macro-box-agent` images), where macro has no sudo or docker.
- `macro.box.role` says whom an image's computers are for: `agent` by
  default with `agentMode` (the Docker agent image: DockerFleet starts it
  only for an agent's computer), else `person`; null (Firecracker) leaves it
  to `macro-restore`, which writes `/run/macro/role`. An `agent` image makes
  `/run/macro-agent-inbox` (macro, 0700) with tmpfiles at boot and starts
  `macro-agent.target` from `multi-user.target`; a restore does both for an
  agent's identity. macrod stages an `ApplyAgent` environment at
  `/run/macro-agent-inbox/agent.env` (it refuses without the directory, so a
  person's computer refuses); `macro-agent-apply.path` (wanted by
  `macro-agent.target`) starts a root unit that refuses unless the role is
  `agent`, claims the staged file by renaming it and reads it only as macro
  (`setpriv`; a symlink macro plants can't make root read or write through
  it), refuses one over 64 KiB whole (macrod refuses to stage one), installs
  it as `/var/lib/macrod/agent.env` (0600, macro) and removes what it
  claimed. The computer's browser network key (`MACRO_BROWSER_NETWORK_KEY`)
  never goes into agent.env: with `OVERRIDE_AGENT_HARNESS_SERVICE_URL`,
  `MACRO_GATEWAY`, `OVERRIDE_AGENT_HARNESS_EGRESS_URL` and `MACRO_API_KEY`
  (for its usage reports) it goes first to `/var/lib/macrod/browser-network.env`
  (root's, 0600), which only `macro-agent-browser-net` loads; an
  environment without one removes that file. The agent image ships
  `/etc/macro-box/keeps-browser-network-key`, so macrod lists
  `browser-network-key` when it dials and only then does Macro send the key;
  an older image is sent none. The agent's sandbox masks the
  inbox, where the staged environment holds the key until it is installed; one staged meanwhile keeps the inbox's name and is installed
  next (the path unit watches `PathChanged` and `PathExists`, so one staged
  after the last claim still starts it; the unit times out after 30 s, so a
  FIFO can't hold it). The agent's own path unit then starts it.
- `macro-agent.service` runs as `macro`. Pi reaches the model gateways using
  enrollment credentials. The agent sandbox masks harnessd's state, and
  the agent's home is provisioned without Claude onboarding settings.
  `KillMode=process` lets calls outlive a restart.
- The agent and every unit of its desktop share one sandbox, in
  `macro-agent.slice`: user `macro` with group `macro-agent`,
  `ProtectHome=tmpfs` with only `/home/macro/agent` (its `HOME`) bound,
  nothing of `/run/user/1000` (macro's user manager and session bus would
  run anything outside it), no capabilities, `NoNewPrivileges`,
  `ProtectSystem=strict` with `/run/macro-agent` writable, and one private
  `/tmp` (`JoinsNamespaceOf` the display), which holds only `:1`'s socket.
  They keep user namespaces (Chromium's sandbox) and W+X memory (JITs). The
  firewall rejects group `macro-agent` on 127.0.0.1:5900 and :9222 (macro's
  own VNC and DevTools) and on its own display's VNC (5901), X port
  (6011) and browser's DevTools port (9224), and neither Xvnc listens on an
  abstract socket.
- A person's take-over of the agent's screen pauses only its computer use;
  nothing freezes the agent. Its runtime refuses its own desktop and browser
  steps while `~macro/agent/state/screen-driver` says a person drives, and
  keeps running. The enforcement is the display: `macro-agent-xgate`
  (`files/macro-agent-xgate.py`, its own user `macro-agent-xgate`) is the
  only thing on `:1`'s socket and relays to Xvnc on loopback TCP `:11`,
  turning XTEST FakeInput, the core SendEvent and WarpPointer, and XInput's
  SendExtensionEvent and XIWarpPointer into NoOperation of the same length
  while `/run/macro-agent-screen/driver` exists (written by the harness, as
  macro, before a take-over counts, which is refused when it can't be, and
  removed on the hand-back; hidden from the agent with `InaccessiblePaths`),
  so not even a Bash `xdotool` reaches the screen. It fails closed: a
  missing or unreadable `/run/macro-agent-screen` holds the input too. It
  logs each change of state and each such error to the journal.
  Screenshots, accessibility and the clipboard still pass (the driver's own
  copy in the agent's Chromium is that client's selection, so the clipboard
  can't be gated). The agent's Xvnc runs with `-SendPrimary=0`.
  `checks.macro-box-agent-xgate` tests its framing and the driver state.
  The browser's DevTools have a gate too: Chromium listens on 9224 and
  `macro-agent-cdpgate` (`files/macro-agent-cdpgate.py`, the same user)
  serves the agent's 9223, relaying HTTP and WebSockets (it drops
  `Sec-WebSocket-Extensions`, so frames are never compressed) and, while
  the driver file exists, answering every `Input.*` call itself with a
  DevTools error instead of passing it, so a Bash Playwright `page.click`
  doesn't reach the page either. Every other method passes (page script
  such as `Runtime.evaluate` of `el.click()` still runs). It fails closed
  the same way and closes a connection it can't follow.
  `checks.macro-box-agent-cdpgate` tests it. Both gates read the driver
  state through `files/macro_agent_gate.py`, beside them in one store
  directory.
- `macro-agent-restart` (from `macro-agent.path`) and the runtime updater's
  switch take one lock, `/run/macro-agent-restart/lock` (root only), so a
  restart never lands mid-switch. No CI job builds the macro-box checks
  (`macro-box-agent-xgate`, `macro-box-agent-cdpgate`, `macro-box-boot`): run
  `nix build .#checks.x86_64-linux.<check>` by hand when you change
  `nix/macro-box`.
- agent.env is a systemd credential (`LoadCredential`), never process
  environment: the runtime reads `MUPPET_CREDENTIALS_FILE`
  (`/run/credentials/macro-agent.service/agent.env`). The runtime contract
  (env, exit codes, last-good) is in `packages/muppet`'s docs; the unit sets
  `AGENT_WORKSPACE=/home/macro/agent/workspace`, `MUPPET_LAST_GOOD_FILE`,
  `MUPPET_RESTART_FILE`, `MUPPET_MCP_SERVERS_JSON` (computer-use-linux on the
  agent's display), `MUPPET_BROWSER_CDP_URL`, `MUPPET_BROWSER_BUSY_DIRECTORY`,
  `MUPPET_BROWSER_NETWORK_FILE` (root's snapshot of the browser's network,
  read for the `browser.exit` span attribute), `DISPLAY`, the agent's bus,
  `PULSE_SERVER`, LiveKit's ffmpeg and the libstdc++ path. A call shares `:1`
  (`ffmpeg-x11grab`) and records the default sink's monitor (`parec`); a
  listening session (`capabilities/listening`) records the same monitor.
- `start-agent run` reads `MACRO_REPO_URL` (HTTP(S), no credentials),
  `MACRO_REPO_TOKEN`, `MACRO_AGENT_USER_ID` (`macro|email`) and
  `MACRO_AGENT_NAME` from the credential file (missing or invalid: exit 78),
  clones into a staging sibling on first start, rewrites the checkout's
  `.git/config` every boot from what git needs (format and extensions,
  `origin` at the current URL, git's identity, the exact-repo credential
  helper `git-credential-agent <credential file>`, never the token, and a
  clone-shaped upstream per branch; a `.git/commondir` is removed), since a
  capability script could write it and git outside the sandbox runs what it
  names; reads no global git config (`GIT_CONFIG_GLOBAL=/dev/null`: the home
  is the agent's to write); passes the runtime `AGENT_GIT_REMOTE_URL` and
  `AGENT_GIT_CREDENTIAL_HELPER`, which its git pins on the command line
  (`gitCommand` in the teammate package); links the
  image's `node_modules` (a `bun.lock` that differs from the image's is
  adopted and committed, unless the agent changed `package.json` from the
  template's first commit; then the boot fails: new packages need a new
  image), lays the agent's library patches over them with the teammate's
  `patches.ts` (`patches/` in its repo; one that doesn't apply leaves its
  package unpatched; a boot that ran with a patch applied and stopped
  unclean before it was healthy, last-good's code included, is followed by
  one with every patch off, kept off until the head or the patches change,
  so the rollback counts on only if that fails too: `agent-stopped` reads
  `patches-boot` and writes `patches-failed`), then execs `bun cli.ts run`
  with `NODE_PRESERVE_SYMLINKS=1`, so packages resolve through the overlay
  (every child inherits it, Claude Code and MCP servers too), and muppet's
  `host/maintenance.ts`, from the workspace's packages, is preloaded when
  the runtime has it. Exit 0 (stop) and 75 (restart after a
  land) are not failures; 78 counts unless the boot was on last-good.
  `agent-stopped` (`ExecStopPost`) counts
  any other exit before the runtime wrote `~/agent/state/last-good` for that
  boot's HEAD, and after 3 the next start
  rolls back with a commit of last-good's tree on top of the broken head,
  which the runtime's next sync pushes, so a pull can't undo it.
- The guest runtime updater inspects the checkout in a transient systemd
  unit. It reuses the agent sandbox and disables network and namespaces for
  inspection. Chromium retains its user namespaces. Boot-time pruning
  requires an empty agent cgroup because children can survive a restart.
- The agent's desktop is five system units in that sandbox, and the display
  and DevTools gates beside them, none in macro's session, wanted by
  `macro-agent-desktop.target`: `macro-agent-display` (Xvnc `:11` on
  loopback TCP 6011, reached as `:1` through `macro-agent-xgate`; VNC
  127.0.0.1:5901),
  `macro-agent-openbox` (what its menu starts stays in the sandbox),
  `macro-agent-bus` (a session bus at `/run/macro-agent/bus` that activates
  only AT-SPI), `macro-agent-sound` (PulseAudio at
  `/run/macro-agent/pulse/native` with the default null sink `agent`, whose
  monitor a call or a listening session records) and `macro-agent-browser` (Chromium with forced
  accessibility, profile `~macro/agent/browser`, DevTools on 127.0.0.1:9224
  behind the DevTools gate on 127.0.0.1:9223, `MUPPET_BROWSER_CDP_URL`). The agent unit neither wants nor is ordered
  after them; `JoinsNamespaceOf` is symmetric, so whichever starts first
  makes the shared `/tmp`. They and computer-use-linux get
  `GSETTINGS_SCHEMA_DIR` with GNOME's `toolkit-accessibility` on by default
  (there is no dconf), which computer-use-linux needs before it reads a tree.
  `xclip` is on the unit's PATH for the clipboard.
- The agent's browser network (`crates/team_agents/AGENTS.md`): every
  agent's browser egresses through a residential proxy Macro leases it from
  its pool, or directly while the pool has none free. The browser always
  starts: whenever residential isn't working (Macro unreachable, a
  setting it can't use, a failed probe, gost exiting, the lease moved or
  expired) it browses directly from the computer's own address, journals
  why, says so in its first tab, tells Macro, and goes back to residential
  at a quiet point. Four parts:
  - `macro-agent-browser-net` (`files/agent-browser-net`, long-running,
    `Type=notify`) runs as the system user `macro-browser-net`, not the
    agent's and not in its group, with `/var/lib/macrod/browser-network.env`
    as its only credential (the computer's browser network key, sent as
    `x-macro-browser-network-key` from a header file; the routes refuse the
    agent's own Macro key, and the unit doesn't start without one), so the
    proxy's credentials stay out of the agent's reach: the leased setting,
    gost's config and socket and unsent failure reports are in
    `/run/macro-browser-net` (0700, that user's), and gost (`pkgs.gost`,
    log level `fatal`, output discarded, config never in argv) runs as
    that user on the unix socket `/run/macro-browser-net/forwarder.sock`.
    It publishes only what the browser starts with to
    `/run/macro-browser-net-public/browser.json` (0644, a directory only
    that user writes): `{mode: "residential", country, timeZone, locale,
    bypass}` or `{mode: "direct", reason, failure, fallback}`
    (`browser_part` in `files/agent-browser-common`), `fallback` being
    null or `{id, proxyId, generation}` (a UUID made when it falls back,
    kept while that fallback lasts, also across its own restart while the
    browser still runs it, and the lease it fell back from), rewritten
    only when it changes and removed when the unit stops
    (`ExecStopPost`). Against the agent harness service
    (`OVERRIDE_AGENT_HARNESS_SERVICE_URL`):
    - `GET /team_agents/me/browser_network` gives a candidate, validated
      whole (`setting_valid`: `proxyId` of `[A-Za-z0-9-]`, integer
      `generation`, `country`, `timeZone`, `locale`, upstream
      `scheme`/`host`/`port`/`username`/`password`, a `bypass` array of
      host patterns, an integer `validForSeconds` when present), fetched
      at start, on `changed`, on any answer after an `unreachable`
      fallback, and when a fallback's retry is due. A fetch that fails, or
      a candidate that can't be used (or whose `validForSeconds` is 0),
      changes nothing but `changed` (below) and is fetched again with a
      backoff (from `DIRECT_SECONDS`, doubling to `FETCH_BACKOFF_SECONDS`,
      600), however often renewals answer. A residential candidate's gost listens
      on staging sockets in its private directory (HTTP for the browser,
      SOCKS for the probe), guarded by the deadline watchdog from its start,
      and is used only once a probe through it reaches `MACRO_GATEWAY` with
      its deadline not passed: then its socket moves to
      `/run/macro-browser-net/forwarder.sock`, where Chromium's relay on
      127.0.0.1:18118 connects, so the browser never uses an unchecked or
      expired candidate (until then its connections fail). A lease moved
      within the same country only moves gost, not the browser.
    - `POST <OVERRIDE_AGENT_HARNESS_EGRESS_URL>/brain/proxy/usage` (the
      agent's brain key) gets `{sessionId, totalBytes}`: gost's running
      total of bytes both ways for one run (read from its metrics on
      127.0.0.1:18119), every minute and as the run ends, in the
      background; telemetry only (`src/proxy_gateway.rs` in
      agent_harness_service).
    - `POST .../renew` sends `{proxyId, generation, fallback}`: the lease
      held (null while none; kept while falling back from it, so Macro
      keeps it) and, while the browser runs a fallback (its own, or the
      one in root's snapshot until a switch away from it is applied),
      `{reason, id, proxyId, generation}`, else null; the same id on
      every renewal while that fallback lasts. It renews every
      `RESIDENTIAL_SECONDS` (300) while root's snapshot (what Chromium
      runs) is residential, else every `DIRECT_SECONDS` (60), and at once
      whenever the snapshot changes. An answer counts only with `lease`
      kept, changed or none. `changed` stops gost at once (Macro may have
      given that proxy to someone else), then fetches the replacement
      unless the backoff is running; without one that fetches and probes,
      the browser falls back to direct (`unreachable`), once: later
      `changed` answers only wait for the backoff. `none` while holding a
      lease goes direct (no residential IP).
    - `POST .../failed` sends `{proxyId, generation, reason, fallbackId}`,
      only after the fallback is published and gost stopped, so a report
      never delays it; each is kept as
      `/run/macro-browser-net/failed-<proxyId>-<generation>.json` and sent
      every round until Macro answers 202, or dropped after an hour, from
      a process of its own, so a slow Macro never holds the loop.
    It falls back to direct, keeping the lease and stopping gost at once,
    on: a failed probe at the start or in a residential round
    (`probeFailed`); gost exiting outside its own stop, whatever its
    status (`forwarderExited`); the provider's validity ending
    (`validForSeconds` from the GET or a kept renewal, counted from when
    the request was sent, checked every `POLL_SECONDS` whatever the
    network does) or no valid renewal past `LEASE_EXPIRY_SECONDS` (600;
    Macro releases after 15 min) on a residential IP (both `unreachable`,
    `failure: expired`); both hold whatever the loop is waiting on (a
    renewal or a probe can take 30 s): a watchdog process stops gost the
    moment the nearer one passes, and a candidate whose validity ran out
    while it was probed is never published. Times are `/proc/uptime` (boot time: counts a
    suspend, never steps back with the wall clock). Each fallback journals
    one line, `browser network: direct fallback reason=<reason>
    failure=<category> id=<id>`; a first fetch that fails is an
    `unreachable` fallback with the fetch's category. `probeFailed` and
    `forwarderExited` are tried again (a fetch and a probe, never a
    browser restart unless it passes) after `RESIDENTIAL_RETRY_SECONDS`
    (600). It is ready once its first fetch is acted on
    (`TimeoutStartSec` 150), so a browser starting with it starts on that;
    78 (agent.env lacks the harness URL, key or `MACRO_GATEWAY`) stops it,
    and the browser browses directly.
  - `macro-agent-browser-forwarder.socket` holds 127.0.0.1:18118 from boot
    until shutdown, whether or not gost runs, and
    `macro-agent-browser-forwarder` (`systemd-socket-proxyd` as
    `macro-browser-net`, `PrivateNetwork`) relays it to gost's socket.
    Chromium talks only to that port, without credentials. Nothing else
    can listen there (PID 1 owns it), so the agent can't impersonate the
    forwarder while gost is down or moving, and a connection then fails
    rather than going elsewhere; the agent can still use the port, but
    can't read the upstream password or reach gost's socket.
  - `macro-agent-browser` first runs `files/agent-browser-check` as root
    (`ExecStartPre=+`), which never refuses: it snapshots the published
    file into `/run/macro-agent-browser-applied.json` (root, 0644; neither
    the agent nor `macro-browser-net` writes it): `{"agent": false}`
    without `agent.env`, else the published browser part with `"agent":
    true`, read once with a bound and `dd iflag=nofollow` and only if it is
    a regular file owned by `macro-browser-net` and valid
    (`browser_valid`); anything else is `{mode: "direct", reason:
    "unreachable", failure: "setting"}`. `files/agent-browser` follows the
    snapshot: plain Chromium without an agent; residential with
    `--proxy-server=http://127.0.0.1:18118`, the bypass list,
    `--disable-quic`,
    `--force-webrtc-ip-handling-policy=disable_non_proxied_udp`,
    `--lang`/`--accept-lang` and `TZ` (journal `browser network:
    residential (<country>)`); direct with no proxy flags,
    `--lang=en-US --accept-lang=en-US,en` and the computer's time zone,
    silently: it opens no page of its own about the network on the agent's
    screen (journal `browser network: direct (no residential IP)` or
    `browsing directly (<reason>)`; Macro records the fallback as a
    `direct` event and the teammate's Computer pane shows the network).
  - `macro-agent-browser-switch` (`files/agent-browser-switch`, in the
    agent's sandbox) compares the published file with root's snapshot
    (`browser_key`; a missing or invalid published file is direct, Macro
    unreachable) and, when they differ, writes
    `/run/macro-agent/browser-network-switch`, journaling `browser
    network: switching to residential` / `to direct (no residential IP)` /
    `to direct (<reason>)`. From residential it asks at once: to direct
    (gost is gone) and to another country (gost already exits there, so
    the time zone and locale must follow now). Every other switch, so
    every one onto a residential IP from direct, waits for a quiet point: no file in `/run/macro-agent/browser-busy`
    (the teammate's busy marker, `MUPPET_BROWSER_BUSY_DIRECTORY`,
    `packages/teammate`'s `browser/busy.ts`) fresher than
    `BUSY_STALE_SECONDS` (120), looking every `BUSY_POLL_SECONDS` (10;
    `… when the browser is quiet`). By design it switches anyway after
    `BUSY_LIMIT_SECONDS` (1800, journaled): a browser busy that long
    still gets onto the network it should be on, and the use is
    interrupted. From direct onto a residential IP (browsing direct draws
    human checks) it goes ahead after `BUSY_DIRECT_LIMIT_SECONDS` (300)
    at the first look no use is in flight: the capability renames a
    finished use's file to `<name>.linger` for its linger, so only files
    without the suffix hold it then (`… switching between steps`). It asks again after `SWITCH_WAIT_SECONDS` (120) if
    nothing changed. A use that marks itself after its last look and
    before the restart (under a second) is interrupted.
    `macro-agent-browser-switch.path` (`PathChanged`) starts
    `macro-agent-browser-restart` (root: `systemctl restart
    macro-agent-browser.service`, `Restart=on-failure`, 60 s). The request
    is only a signal: root reads nothing from it and never writes, renames
    or removes anything in `/run/macro-agent`, so the agent can only
    restart its own browser.
  `macro-agent-browser-network.path` (`PathChanged` on `agent.env`) starts
  `macro-agent-browser-network-restart` (root, `files/agent-browser-apply`,
  `Restart=on-failure`, 60 s): with an agent it restarts the browser
  network and the switcher (not the browser: the switcher restarts it if
  what it runs on changes, so an apply that keeps failing never restarts
  Chromium); without one it stops both, removes the published file and the
  private ones (directories only `macro-browser-net` writes), and restarts
  the browser plain. Failures are fixed categories
  (`files/agent-browser-common` and `-probe`: `connect`, `timeout`,
  `auth`, `tunnel_refused`, `forwarder`, `exited`, `status`, `invalid`,
  `setting`, `expired`, `config`), never curl's or gost's words, which name
  hosts.
- `harnessd.service` runs `harnessd serve` as `macro` (socket
  `/run/harnessd/harnessd.sock`, RuntimeDirectory 0700; restarts always) with
  the unwrapped pinned Claude Code. The control plane execs `harnessd` (the
  client, on PATH) through the fleet. Its state, the Claude credential
  `<state>/claude/credential.json`, is `/home/.system/harnessd` with a data
  disk, else `/var/lib/harnessd` (tmpfiles, macro, 0700). See
  `crates/harnessd/AGENTS.md`.
- `claude` on PATH (and so macrod's `CLAUDE_CODE_EXECUTABLE`) is
  `_claude-wrapper.nix` over `files/claude-wrapper`: when the credential file
  has a token it unsets `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`,
  `ANTHROPIC_API_KEY` and `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` and
  exports `CLAUDE_CODE_OAUTH_TOKEN` (the customer's plan); with no file it
  changes nothing (Macro credits); an unreadable file or one without a token
  keeps the gateway env and warns on stderr without the token. Never write
  `~/.claude/.credentials.json`.
- Its `--ignore-stdin-eof` keeps systemd's closed stdin from stopping the daemon.
- Both units get PATH `/run/wrappers/bin:/run/current-system/sw/bin`, so agents
  find the same tools as a login shell.
- New users get `/etc/skel`: the default skills and the chrome-devtools MCP
  entry in `~/.claude.json`, as real files; macro's home is seeded from it.
  `~/.claude.json` also carries the settings Claude Code's first start writes
  (`_claude-first-run.nix` runs the pinned Claude Code once at build time
  against the stand-in model in `files/warmup-turn.mjs`), only booleans and
  `migrationVersion`, never a per-install id: without them a computer's
  first session spends 0.3-1.3 s more in `session/new`.
- User services for `macro` (lingering, `ConditionUser=macro`):
  `macro-display` (Xvnc `:0`, VNC 127.0.0.1:5900, no auth, no
  readiness-probe blacklist), `macro-openbox`, `macro-chromium` (profile
  `~/.config/chromium`, CDP 127.0.0.1:9222), and
  `macro-chrome-devtools-mcp.socket` (`files/mcp-spare.mjs`): socket
  activation on `~/.cache/macro-mcp/chrome-devtools.sock`, so nothing runs
  until a computer's first session connects; that session's chrome-devtools
  MCP server starts then, and after it answers one more is started and kept
  loaded for the next session. skel's MCP entry is `socat` to that socket,
  so every session after the first gets a server that answers in
  milliseconds instead of loading for ~0.6 s before the first turn (Claude
  Code waits for it). Each session still gets its own server process. The
  socket is in macro's home, out of the agent sandbox's reach.
  chrome-devtools-mcp preloads `files/cdp-wait.mjs`: its lookup of
  Chromium's DevTools endpoint retries a refused connection for up to 10 s,
  so a browser call made right after a restore, before Chromium listens on
  9222, waits instead of failing.

## Firecracker computers

The host boots `macro-box-firecracker` once with no identity, snapshots it,
and restores every computer from that snapshot. Contract with the host:

- Drives: the rootfs first (`/dev/vda`), the computer's volume second
  (`/dev/vdb`). The golden boot has a placeholder under 64 MiB there and never
  mounts it; the host points the drive at the computer's volume, an ext4
  filesystem, before resuming.
- MMDS v2 on the one NIC (`eth0`, static `169.254.0.2/16` from the image).
  The golden VM has MMDS but no `macro.identity` (404 → nothing happens; an
  unreachable MMDS fails `macro-restore`). Before resuming a restore, or
  starting a computer from its own disk, the host puts
  `{"macro": {"identity": {"id", "role", "image", "time_unix_ms", "network": {"address",
  "gateway", "dns" (at least one resolver), "mac"?}}, "enrollment":
  <Enrollment>}}` and removes
  `macro.enrollment` once macrod connects.
- `macro-restore.service` (oneshot; restarts after 50 ms on failure, a
  safety net: the failing command is in the journal) runs at every boot, and the
  host starts it after every restore and wake through its guest agent
  (`systemctl start macro-restore.service`; its exit status is the result,
  and it logs each step's milliseconds and writes them to
  `/run/macro-restore/timings.json`). Each run writes `identity.image` (the
  image of the system disk the host boots, which the image's own files
  can't know; an older host sends none) to `/run/macro/image` (0644), or
  removes it when that is missing or malformed. The guest cannot see a restore itself: the
  6.18 vmgenid driver reseeds the kernel RNG and sends no uevent. It steps the
  clock forward to `time_unix_ms` when the guest is behind (never back).
  A wake (same `id` as last applied, `/home` mounted) stops there. Otherwise,
  for a new `id` it writes a new `/etc/machine-id` (boot_id stays the
  golden's: set once per boot, nothing keys on it); it sets the address,
  default route and DNS with `ip`/`resolvectl` (the guest keeps the golden's
  MAC: each computer has its own netns, and changing it takes eth0 down) and writes the same in
  the drop-in `/run/systemd/network/10-eth0.network.d/identity.conf` (a
  `/run` file named like the image's `/etc` one would lose to it; static, no
  DHCP or router advertisements, so no DUID); waits for the volume's new
  size, drops the placeholder's block cache, requires an ext4 filesystem
  (the host attaches the volume formatted: no mkfs or resize on this path)
  and lets systemd mount `/home` on the way to macrod (`home.mount`, no fsck,
  asserts `/run/macro/home-ready`, so nothing mounts the placeholder). It
  starts, without waiting,
  `macro-home.target` (`macro-home-setup`: macro's home, tmpfiles for
  `/home` and lingering for the desktop; then macrod-enroll, macrod,
  harnessd) and `macro-restore-settle` (networkd reads the drop-in;
  journald and systemd-random-seed restart for a new identity; timesyncd
  restarts).
- The host sizes the rootfs before the golden boot (systemd-growfs grows it
  then). It may grow either drive later (patch it to a larger file); the
  kernel's `RESIZE=1` uevent starts the `macro-grow@` instance for it, which
  runs `systemd-growfs` on the drive's mount point (`resize2fs /dev/vda`
  fails: /proc/mounts names the kernel-mounted root `/dev/root`).
- No systemd unit has a watchdog (`WatchdogSec=0` drop-ins for every
  systemd daemon that ships one): a resume advances the clocks by the
  golden's age or the hibernation's length (kvm-clock with the host's
  `clock_realtime`), which would fire every watchdog at once and kill
  networkd, resolved and journald. macro-restore also retries `resolvectl`
  for a second while resolved starts.
- Until then nothing that needs `/home` runs: those units are wanted by
  `macro-home.target`, Docker starts only from its socket and requires
  `home.mount`, and macro does not linger. `macro-prewarm` reads their
  programs into the page cache so the snapshot holds them, and loads the
  agent runtime's start once (as nobody, no environment, exit 78) so Bun
  and the files it reads are cached too; any other exit fails the unit, and
  so the golden boot.
- `firecracker-guest-agent.service` (root, from boot, also in the golden
  boot) runs the host's programs over vsock port 1024
  (`services/firecracker_guest_agent_service`). The host snapshots the golden boot once
  `systemctl is-system-running --wait` answers through it: `macro-prewarm`
  is a oneshot of `multi-user.target`, so that waits for it too.
- Only root reaches MMDS, which holds the enrollment until it is claimed:
  the firewall rejects other users' packets to 169.254.169.254 and drops
  forwarded ones (Docker containers).
- Nothing that makes a long-lived secret runs before a restore: every
  computer can read the golden snapshot's memory.
- Enrollment reads `macro.enrollment` from MMDS (`macro.box.enrollFrom =
  "mmds"`); no credential is in the image or the snapshot.
- One image and one golden for a person's computer and an agent teammate's.
  The Firecracker image is built with `agentMode` (macro has no sudo rule or
  docker group in /etc; the agent's units exist). `macro-restore` reads
  `macro.identity.role` (required: the host always sends it) once per identity, before
  anything of macro's runs, and writes it to `/run/macro/role`: `person` →
  `/run/sudoers.d/macro` (NOPASSWD, sudo's `@includedir /run/sudoers.d`) and
  an ACL `user:macro:rw` on `/run/docker.sock`; `agent` → no sudo or Docker,
  `/run/macro-agent-inbox` (macro, 0700) and `macro-agent.target`, which
  alone wants the agent, its path unit and `macro-agent-apply.path`
  (`macro.box.role` is null; the inbox contract is above). Its desktops
  wait for the agent, so two Chromiums and two Xvncs don't compete with
  macrod's enrollment and the agent's start on the way to its online report:
  `macro-agent-desktop.path` starts `macro-agent-desktop.target` when the
  runtime writes last-good (a healthy boot, as it reports online), and
  `macro-agent-desktop.timer` 30 s after the agent's target if it hasn't.
  The target also wants `macro-desktop`: `macro-home-setup` writes
  `/run/macro/desktop-deferred` on an agent's computer before lingering,
  macro's `macro-display`, `macro-openbox` and `macro-chromium` skip their
  start while it exists (`ConditionPathExists=!`), and `macro-desktop`
  removes it and starts them in macro's manager. A cold boot finds lingering
  already on the root disk, so `macro-desktop-defer` (before logind) writes
  the marker from the role `macro-restore` keeps in
  `/var/lib/macro-restore/role`. The agent's wakes can start before its
  healthy boot: its browser, captcha solving, clipboard and call sharing
  wait up to 45 s for DevTools, `:1` or PulseAudio, then fail naming the
  one that didn't come up
  (`packages/teammate/behavior/context/desktop-ready.ts`), and
  `computer-use-linux` starts through a wrapper that waits up to 45 s for
  `:1` and the agent's bus. A screen viewer retries for about 25 s. macro's
  sessions' browser calls wait only 10 s for 9222 (`cdp-wait.mjs`), so one
  made in the first 30 s on an agent's computer can fail. A person's
  computer starts both as before.

## Running the Docker image

```sh
docker run -d --privileged --cgroupns=private --tmpfs /run --tmpfs /run/lock \
  -v ./enrollment.json:/run/macro/enrollment.json:ro macro-box:latest
```

`--tmpfs /run` keeps systemd from mounting its own `/run` over the
enrollment bind mount. Without the mount, `macrod-enroll` fails with the
missing-file message (`docker exec <id> journalctl -u macrod-enroll`).

## Data disk and image updates

A running computer is updated by replacing its root disk with a new image,
never by `nixos-rebuild` inside the guest. Everything that must survive lives
on the data disk: the block device `macro.box.dataDisk` (null keeps state on
the root disk, as Docker guests do), formatted ext4 on first boot, grown with
the volume, and mounted at `/home` in the initrd. It holds every home
(`~macro/work`, `~/.claude`, `~/.macrod` with `macrod.toml`, the Chromium
profile) and `/home/.system/macrod`, which `/var/lib/macrod` links to (the
enrollment marker), and Docker's data root `/home/.system/docker`. The root
disk, `/etc/passwd` included, comes from the image: users created at runtime
and store paths do not survive (a teammate's Home Manager configuration and
generations do, and its next switch builds them again). Size the volume for Docker images
too. After an update, `macrod-enroll` finds the marker on the data disk and no
newer generation, and keeps the enrollment; macrod reconnects with its
existing credentials: no new pairing and no Claude login.

## Checks

- `nix build .#checks.x86_64-linux.macro-box` boots `_guest.nix` in a NixOS
  test VM, every node on this tree's `.#macro-agent-runtime` rather than the
  pinned image runtime, so it tests today's teammate on today's starter:
  enrollment fails with its reason, macrod's ordering and user, a
  late enrollment still starts macrod,
  `macrod detect-agents` reports Claude Code with nothing to install, the
  tools are on macro's PATH, a downloaded glibc binary runs through nix-ld,
  and Xvnc and Chromium's CDP port come up, and the chrome-devtools MCP
  connector in `~/.claude.json` reaches a server that answers `initialize`
  (socket-activated: nothing runs before the first connection), and a
  browser call made while Chromium is still starting succeeds. A second image then boots from
  the first one's data disk and keeps the home files, Claude credentials and
  enrollment marker; enrollment runs and its check passes without a source.
  The first VM (a person's image) has no inbox or apply unit.
  A third VM boots the guest in agent mode: macro has no sudo or docker
  group; the inbox exists from boot (macro, 0700); the agent stays down
  without `agent.env`; its Chromium serves
  DevTools on loopback only with a profile under its home; the `agent` sink
  and its monitor exist; the listening capture (parec on the monitor, 16 kHz
  mono PCM16) reads an idle desktop as silence under the capability's gate
  and a tone played into the sink well above it; while a person drives, its
  input stops at the display gate and its DevTools refuse `Input.*` calls
  but still evaluate and take screenshots, its slice is not frozen and
  its display answers, and both pass again after the hand-back; the
  clipboard round-trips on `:1`; AT-SPI reports
  `IsEnabled`; computer-use-linux lists Chromium's
  window, reads its AT-SPI tree and returns a screenshot PNG; the agent rejects a credentialed repo URL without
  contacting the repo; an environment macro stages in the inbox is installed
  (0600 macro, inbox's file removed) and restarts it, and it clones from an
  in-VM git server, links the image's packages and runs, without its
  credentials in its environment or the rest of macro's home in its view;
  neither the agent's unit nor Openbox can reach `systemd-run --user`,
  macro's session bus, its files, `:0`, 5900 or 9222, and the agent's
  browser can't open macro's files or DevTools;
  the teammate unit has no Claude sign-in environment or onboarding file
  and cannot read the harnessd credential fixture;
  three failed boots of a broken commit roll the workspace back to last-good;
  the restart marker restarts it; against a stand-in Macro (the agent
  harness service's browser network GET, renew and failed, answering
  renewals from the lease they name, logging each renewal's lease and
  fallback id and each failure's reason and fallback id, with outages of
  all three, the GET only or `failed` only, and a provider validity) and
  pools (`files/test-browser-network.py`, timers shortened in the test),
  where every direct case checks the browser is up, its first tab says
  why, it has no proxy, and a site loads without a pool: Macro's `direct`
  starts the browser direct in `en-US` with no gost; a residential lease
  reaches a site through gost and the pool in the country's time zone
  while Macro's host bypasses it, renewing with its generation, with gost
  running as `macro-browser-net` on its unix socket, 127.0.0.1:18118 held
  by PID 1, the agent unable to read its private directory, gost's
  environment or the pool's password anywhere it can read, or to write
  the published file or root's snapshot, and the password in no argv or
  log; a lease Macro moves to another proxy in the same country moves gost
  without restarting the browser; one it takes back (`none`) switches to
  direct and stops gost; while direct, a new lease waits for the busy
  marker to go (renewing meanwhile), and past the direct limit switches
  as soon as only a finished use's linger file is left; a pool stopped
  mid-session falls back at once even while busy, its `failed …
  probeFailed` report kept in its own file until Macro takes it, the same
  fallback id on every renewal and the report, and is tried again once
  back; a leased pool that is unreachable keeps the browser direct and
  Macro's next lease brings it back; gost stopped by SIGTERM falls back
  (`forwarderExited` reported and renewed) and is tried again; a lease
  Macro moves while its GET fails stops gost on the old proxy at once and
  switches to direct once (the agent can't listen on 18118 meanwhile),
  later renewals and a setting missing its bypass list switching nothing,
  and the good setting brings it back; a provider validity running out
  falls back on time; Macro unreachable when the browser network starts
  starts the browser direct (`failure=status`) and the first renewal that
  gets through carries the `unreachable` fallback; the browser network's
  process killed leaves the browser direct until it is back; a browser
  network that can't start (its credential fails) leaves the browser
  direct while the apply is retried; a link the agent plants at the
  switch request restarts its browser and nothing else (root never
  follows or removes it); root's check snapshots direct, Macro
  unreachable, for a published file that is missing, linked, someone
  else's or invalid; a lease Macro can't renew past the (shortened) local
  expiry falls back to direct, renews naming the lease with its
  `unreachable` fallback, and goes back to it when Macro answers; the wall
  clock stepping back and forward expires nothing and restarts nothing;
  removing the file stops the agent, the browser network and the
  switcher, the browser runs plain again with no published or private
  files or gost, and no browser network journal names Macro's hosts or a
  pool.
  A fourth VM enrolls from a file against `files/test-fake-macro.py` on
  loopback while `network-online.target` never comes: the claim and macrod's
  runtime connection still go through, and neither unit is ordered after it.
  The fake Macro sends this person's computer an `ApplyAgent`, which macrod
  refuses: no inbox, no `agent.env`.
- The image ships the agent runtime (`packages/teammate`, `packages/muppet`
  and their packages) of the release `image-runtime.json` pins, not this
  tree's: a teammate boots on it, then the release rollout moves it to its
  channel's release. The image rollout still builds only from a commit
  where `packages/teammate`'s `bun run check` passes. A harness deploy changes only the seeded starter agent
  (`docs/runbooks/firecracker-computers-rollout.md`).
- The image runtime pin, `image-runtime.json`: `sourceSha` (the release's
  commit on `main`), `version` and `digest` (the release record's), and
  `drvPath`, the record's derivation, which evaluation checks against the
  commit's `.#macro-agent-runtime`, so the image builds exactly what was
  released. `_image-runtime.nix` evaluates that commit's flake
  (`builtins.getFlake "github:macro-inc/macro/<sourceSha>"`): the
  repository is public, so no credentials are needed, and the first
  evaluation on a machine downloads that commit's source once (~500 MB in
  the store). The pin is always a release (`version` is required; boot
  an unreleased runtime with `macro.box.agent.runtime`), and ships
  `identity` (`<sourceSha>:<digest>`, linked beside the release's files),
  so the updater answers the rollout's request for that release as already
  ready on a computer still on its image.
  Bump it to a newer release of the major the release channels roll out,
  never across majors: the updater checks every update's revision against
  the image runtime too, so a pin in an older major refuses the channel's
  releases (exit 6). Bump it when a channel moves to a new major (before
  images built for it ship), and otherwise when new teammates should boot
  on a newer runtime. Take `version`, `sourceSha` and `digest` from the
  release record or the **Teammate runtime release** run's `Released
  teammate runtime` line, and `drvPath` from the record or
  `nix eval --raw github:macro-inc/macro/<sourceSha>#macro-agent-runtime.drvPath`.
  A bump changes the image; a teammate-only change doesn't.
- `main` releases each new `.#macro-agent-runtime` derivation at the next
  patch of `packages/teammate`'s major.minor; a change to the starter's
  dependency fields or the teammate's `muppetApi` needs a new major (PR
  check `teammate runtime version`). `docNames` in `_agent-runtime.nix`
  keeps package docs out of the runtime. Keep the release workflow's
  `PATHS` (`tooling/xtask/crates/xtask_workflows/src/workflows/teammate_runtime_release.rs`)
  in step with its filesets and `docNames`.
  Never delete or edit a release record or `contracts/<major>.json` in the
  bucket: the release's patch search assumes contiguous patches, and S3
  can't tell a missing key from a denied one without list permission.
- After `packages/teammate/bun.lock` changes, update `outputHash` in
  `_agent-runtime.nix` from the fetch derivation's reported `got:` hash.
- To upgrade computer-use-linux, change `version` in
  `_computer-use-linux.nix` and take `hash`, then `cargoHash`, from the
  build's `got:` lines, then run `checks.x86_64-linux.macro-box-desktop`.
- `nix build .#checks.x86_64-linux.macro-box-desktop` boots an agent
  computer and drives its desktop as the agent would: computer-use-linux
  from the agent's MCP config, under the same bubblewrap prefix as the
  agent's tools (`files/test-desktop-drive.py`). The server's `doctor` must report
  no blockers. It types a URL into Chromium's
  address bar, opens the system file picker from a page's file input,
  picks a file by keys (Chromium's GTK picker has no accessibility tree;
  Ctrl+L, the path, Alt+O: Enter doesn't confirm it), checking each step
  through DevTools. Last it opens Mousepad (the image's text editor) with
  only the environment the agent gives its children, finds it in the
  accessibility tree, types into it and saves with Ctrl+S
  (`files/test-desktop-app.py`).
- `nix build .#checks.x86_64-linux.macro-box-firecracker-restore` boots the
  guest with `_firecracker-restore.nix` in QEMU (stock kernel and disks),
  a stand-in MMDS (`files/test-mmds.py`): the
  golden boot leaves `/home`, macrod, harnessd, Docker and macro's session
  down; the host's `systemctl start macro-restore` after writing an identity
  steps the clock, sets a
  new machine id, the address and MAC, mounts the (host-formatted) `/home` and starts
  harnessd and macro's session, and enrollment fails with the MMDS reason;
  `block_resize` of the volume grows the mounted `/home`; a
  repeat with the same id is a wake and keeps the machine id and files, another id changes
  it, and a cold boot mounts `/home` at boot. The first identity is a
  person's (macro has sudo and the Docker socket, no agent units, its
  desktop up, and `macro-agent-apply` refuses even an inbox made by hand);
  the second an agent's (no sudo; the desktops wait until last-good is
  written; an environment macro puts
  in the inbox is installed as `/var/lib/macrod/agent.env`, 0600 macro).
  The cold boot, as an agent that never starts, gets both desktops from
  the timer, not before.
- `nix build .#checks.x86_64-linux.macro-box-home` boots an agent computer
  and uses Home Manager as the teammate does, in its sandbox's mount view
  with its PATH: the starter's `home/` in a brain checkout, a package added
  and switched to is on PATH, a second generation, rollback by activating
  the previous one, a reboot that activates it again (`active`), and an
  image update (its store paths deleted) that leaves `needs-switch` until a
  switch brings the tools back. The VM is offline, so both generations are
  built on the host from the same inputs; a switch inside that needed a
  build would fail, so it also proves the brain's flake evaluates to the
  image's nixpkgs. Run it after changing `_home.nix`, `_macro-base/`, the
  starter's `home/` or the `home-manager` input.
- `nix build .#checks.x86_64-linux.macro-box-claude-wrapper` runs
  `files/claude-wrapper` against a fake claude: no credential, a credential,
  an unreadable one and one without a token.
- `nix build .#checks.x86_64-linux.macro-box-image-runtime-settings` loads
  the pinned image runtime (the VM test boots this tree's instead) and has it
  read `agent.json` the way its start does
  (`files/test-image-runtime-settings.ts`): rendered from this tree's
  starter as `crates/agent_git` seeds a new teammate, without `model` and
  `thinking` as the model migration leaves it, and with a key a newer
  harness added. Run it after bumping the pin.
- `nix build .#checks.x86_64-linux.macro-box-boot` runs
  `files/test-start-agent.sh`: start-agent's lock adoption, patches, rollback
  and muppet API check (the code's `muppetApi` against the image's
  `apiLevel`), its rewrite of a hostile `.git/config`, `commondir` and global
  config (a boot that commits runs none of it), and agent-stopped's failure
  count, against local git repositories. Then `files/test-agent-people.sh`
  runs `macro-agent-people` on this tree's `.#macro-agent-runtime` (so it
  builds that): it answers `list` on invented records, counts a planted
  link as unreadable without reading it, keeps a caller's `BUN_OPTIONS`
  from Bun, exits 2 on a bad request, 3 when the selected bundle or the
  image runtime has no `people-view.ts`, and 1 on a broken selection.
- `tests/runtime-bundles/run.sh [image]` boots a disposable Docker agent
  computer with synthetic input and exercises the systemd update
  transaction, bridge, rollback and recovery.
- `nix build .#checks.x86_64-linux.macro-box-claude-agent-acp` runs ACP
  `initialize` against the adapter. Evaluation fails when its version differs
  from macrod's pin in `crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs`;
  run `claude-agent-acp/lock.sh` after changing the pin.
- `nix build .#macro-box-claude-code`: keeps nixpkgs' binary patching, wrapper
  and version check. `_claude-code.nix` pins the minimum version required by
  the models computers default to. Regenerate its hash from that version's
  upstream `https://downloads.claude.ai/claude-code-releases/<version>/manifest.json`
  (`platforms.linux-x64.checksum`) when upgrading.
- `$(nix build --no-link --print-out-paths .#macro-box-docker) | docker load`
  and the Docker smoke test above.
- `files/test-docker-agent-inbox.sh <agent image> <person image>` (its
  header has the commands; needs Docker and skopeo) runs both locally built
  Docker images as DockerFleet does against `files/test-fake-macro.py` on
  each container's loopback: the agent's macrod stages the `ApplyAgent`
  environment, it is installed as `agent.env` and `macro-agent` starts; the
  person's macrod refuses it. Images load under a throwaway tag, never
  `:latest`.

- `nix/macro-box/kernel/update.sh` regenerates the Firecracker kernel config
  after a change to the fragment, the pinned Firecracker revision or nixpkgs'
  6.18 kernel; it fails when a fragment line does not survive
  `olddefconfig` (an unmet dependency). A module the guest needs must go in
  the fragment: the kernel loads none.

## Gotchas

- import-tree imports every `.nix` file under `nix/`; helpers start with `_`.
- Declare everything as NixOS options; keep shell only for runtime logic
  (the enrollment probe, waiting for the X socket).
- `/etc/systemd/system` is read-only on NixOS: declare units here, never at
  runtime.
- Keep state that must survive an update on the data disk. A sandboxed unit
  that needs it uses `ProtectHome=tmpfs` with `BindPaths`; `ProtectHome=yes`
  hides it.
- The NixOS test VMs replace `fileSystems`, so `_vm-test.nix` declares the
  data disk mount again.
- `environment.etc` entries that `useradd` copies or programs rewrite need a
  `mode`, or they are symlinks into the store.
- DockerFleet enforces recorded vCPU and memory limits through cgroups without
  CPU pinning; dev-only Docker guests still see host totals in `/proc` and
  `nproc`. Do not add lxcfs.
- No managed `managed-mcp.json`: it takes exclusive control of MCP servers and
  would block the Macro servers macrod forwards; chrome-devtools is
  registered in user scope instead.
